package org.escritorio.yt;

import android.app.*;
import android.content.*;
import android.net.Uri;
import android.speech.RecognizerIntent;
import java.io.*;
import java.nio.file.*;
import java.util.List;
import java.util.concurrent.*;

final class Documents {
    private final MainActivity activity;
    private static final int REQUEST=52;
    private volatile CompletableFuture<Intent> pending;
    private volatile Uri exportUri;
    Documents(MainActivity a){activity=a;}
    String name(Uri uri){
        try(android.database.Cursor c=activity.getContentResolver().query(uri,new String[]{android.provider.OpenableColumns.DISPLAY_NAME},null,null,null)){
            if(c!=null&&c.moveToFirst()&&c.getString(0)!=null)return c.getString(0);
        }catch(RuntimeException ignored){}
        return uri.getLastPathSegment()!=null?uri.getLastPathSegment():"Archivo local";
    }
    String pick(String action) throws Exception{
        CompletableFuture<Intent> future=new CompletableFuture<>();
        synchronized(this){if(pending!=null)throw new IOException("Hay otro selector abierto");pending=future;}
        try {
            if(action.equals("folder")){
                File[] dirs=activity.getExternalFilesDirs(android.os.Environment.DIRECTORY_DOWNLOADS);
                java.util.ArrayList<String> choices=new java.util.ArrayList<>();
                choices.add(new File(activity.getFilesDir(),"Descargas").getAbsolutePath());
                for(File d:dirs)if(d!=null)choices.add(d.getAbsolutePath());
                activity.runOnUiThread(()->new AlertDialog.Builder(activity).setTitle("Carpeta de descargas")
                    .setItems(choices.toArray(new String[0]),(dlg,n)->future.complete(new Intent().putExtra("folder",choices.get(n))))
                    .setOnCancelListener(dlg->future.complete(null)).show());
            }else{
                Intent i;
                if(action.equals("voice")){
                    i=new Intent(RecognizerIntent.ACTION_RECOGNIZE_SPEECH);
                    i.putExtra(RecognizerIntent.EXTRA_LANGUAGE_MODEL,RecognizerIntent.LANGUAGE_MODEL_FREE_FORM);
                    i.putExtra(RecognizerIntent.EXTRA_PREFER_OFFLINE,true);
                }else if(action.equals("export")){
                    i=new Intent(Intent.ACTION_CREATE_DOCUMENT).setType("application/octet-stream");
                    i.putExtra(Intent.EXTRA_TITLE,"biblioteca.sqlite3");i.addCategory(Intent.CATEGORY_OPENABLE);
                }else{i=new Intent(Intent.ACTION_OPEN_DOCUMENT).setType("*/*").addCategory(Intent.CATEGORY_OPENABLE);
                    if(action.equals("media"))i.putExtra(Intent.EXTRA_MIME_TYPES,new String[]{"video/*","audio/*"});
                }
                activity.runOnUiThread(()->{try{activity.startActivityForResult(i,REQUEST);}catch(Exception e){future.completeExceptionally(e);}});
            }
            Intent result=future.get(5,TimeUnit.MINUTES);
            if(result==null)return "";
            if(action.equals("folder"))return result.getStringExtra("folder");
            if(action.equals("voice")){
                List<String> words=result.getStringArrayListExtra(RecognizerIntent.EXTRA_RESULTS);
                if(words==null||words.isEmpty())throw new IOException("No se reconoció la voz");
                return words.get(0);
            }
            Uri uri=result.getData();if(uri==null)return "";
            if(action.equals("media")){
                activity.getContentResolver().takePersistableUriPermission(uri,Intent.FLAG_GRANT_READ_URI_PERMISSION);
                return uri.toString();
            }
            if(action.equals("export")){exportUri=uri;return File.createTempFile("export-",".sqlite3",activity.getCacheDir()).getAbsolutePath();}
            String suffix=".data";
            try(android.database.Cursor c=activity.getContentResolver().query(uri,new String[]{android.provider.OpenableColumns.DISPLAY_NAME},null,null,null)){
                if(c!=null&&c.moveToFirst()){String n=c.getString(0);int i=n.lastIndexOf('.');if(i>=0&&n.substring(i).matches("\\.[a-zA-Z0-9]{1,8}"))suffix=n.substring(i);}
            }
            File file=File.createTempFile("import-",suffix,activity.getCacheDir());
            try(InputStream in=activity.getContentResolver().openInputStream(uri)){Files.copy(in,file.toPath(),StandardCopyOption.REPLACE_EXISTING);}
            return file.getAbsolutePath();
        }finally{synchronized(this){pending=null;}}
    }
    void result(int req,int res,Intent i){CompletableFuture<Intent> f=pending;if(req==REQUEST&&f!=null)f.complete(res==Activity.RESULT_OK?i:null);}
    void finishExport(File file)throws Exception{
        Uri u=exportUri;if(u==null)throw new IOException("Falta el destino de la copia");
        try(OutputStream out=activity.getContentResolver().openOutputStream(u,"wt")){Files.copy(file.toPath(),out);}
        finally{exportUri=null;file.delete();}
    }
    void close(){CompletableFuture<Intent> f=pending;if(f!=null)f.complete(null);}
}
