package org.escritorio.yt;

import android.app.*;
import android.content.*;
import android.content.pm.PackageManager;
import android.content.res.Configuration;
import android.media.AudioManager;
import android.net.Uri;
import android.os.*;
import android.speech.RecognizerIntent;
import android.util.Rational;
import android.view.*;
import android.widget.*;
import androidx.browser.customtabs.CustomTabsIntent;
import androidx.media3.ui.PlayerView;
import com.yausername.ffmpeg.FFmpeg;
import com.yausername.youtubedl_android.YoutubeDL;
import org.json.*;
import java.io.*;
import java.lang.ref.WeakReference;
import java.nio.file.*;
import java.util.concurrent.*;

public final class MainActivity extends NativeActivity {
    static WeakReference<MainActivity> current = new WeakReference<>(null);
    private PlayerView movie;
    private WindowManager.LayoutParams movieLayout;
    private JSONObject captionStyle;
    private int[] bounds = {0,0,0,0};
    private boolean music, videoActive;
    private String decoders;
    private volatile boolean toolsReady;
    private volatile String insets="0,0,0,0";
    private volatile boolean pinned;
    private boolean enteringPip;
    private boolean openingBrowser;
    private final java.util.concurrent.atomic.AtomicReference<String> shared = new java.util.concurrent.atomic.AtomicReference<>("");
    private final Documents documents = new Documents(this);
    private final AppUpdates updates = new AppUpdates(this);
    private final GoogleSession google = new GoogleSession(this);
    private final Handler main = new Handler(Looper.getMainLooper());

    @Override public void onCreate(Bundle state) {
        current = new WeakReference<>(this);
        super.onCreate(state);
        setVolumeControlStream(AudioManager.STREAM_MUSIC);
        View decor=getWindow().getDecorView();
        decor.getViewTreeObserver().addOnGlobalLayoutListener(()->{
            android.graphics.Rect rect=new android.graphics.Rect();
            int[] origin=new int[2];
            decor.getWindowVisibleDisplayFrame(rect);
            decor.getLocationOnScreen(origin);
            insets=Math.max(0,rect.left-origin[0])+","+Math.max(0,rect.top-origin[1])+","
                +Math.max(0,origin[0]+decor.getWidth()-rect.right)+","+Math.max(0,origin[1]+decor.getHeight()-rect.bottom);
        });
        accept(getIntent());
        if (PlaybackService.active != null) attached(PlaybackService.active);
    }
    @Override protected void onNewIntent(Intent intent) {super.onNewIntent(intent);setIntent(intent);accept(intent);}
    private void accept(Intent intent) {
        if (Intent.ACTION_SEND.equals(intent.getAction())) {
            String text=intent.getStringExtra(Intent.EXTRA_TEXT);
            if(text!=null) shared.set(text);
        } else if (Intent.ACTION_VIEW.equals(intent.getAction()) && intent.getData()!=null && "content".equals(intent.getData().getScheme())) {
            shared.set(intent.getDataString());
        }
    }
    private File folder(String id) {
        if ("cache".equals(id)) return getCacheDir();
        if ("native".equals(id)) return new File(getApplicationInfo().nativeLibraryDir);
        if ("downloads".equals(id)) {
            File dir=getExternalFilesDir(Environment.DIRECTORY_DOWNLOADS);
            return dir!=null?dir:new File(getFilesDir(),"Descargas");
        }
        return getFilesDir();
    }
    private synchronized void extractorAsset() throws Exception {
        File dest=new File(getFilesDir(),"bin/yt-dlp");
        if(dest.isFile())return;
        Files.createDirectories(dest.getParentFile().toPath());
        File tmp=File.createTempFile("yt-dlp",".part",dest.getParentFile());
        try(InputStream in=getAssets().open("yt-dlp")){
            Files.copy(in,tmp.toPath(),StandardCopyOption.REPLACE_EXISTING);
            Files.move(tmp.toPath(),dest.toPath(),StandardCopyOption.ATOMIC_MOVE);
        }finally{tmp.delete();}
    }
    private synchronized String extractor() throws Exception {
        extractorAsset();
        if(!toolsReady){YoutubeDL.getInstance().init(this);FFmpeg.getInstance().init(this);toolsReady=true;}
        return new File(getNoBackupFilesDir(),"youtubedl-android").getAbsolutePath();
    }
    private synchronized String decoders() throws JSONException {
        if(decoders!=null)return decoders;
        JSONObject available=new JSONObject();
        android.media.MediaCodecList codecs=new android.media.MediaCodecList(android.media.MediaCodecList.REGULAR_CODECS);
        for(android.media.MediaCodecInfo info:codecs.getCodecInfos()){
            if(info.isEncoder())continue;
            boolean hardware=Build.VERSION.SDK_INT>=29&&info.isHardwareAccelerated();
            for(String type:info.getSupportedTypes()){
                if(type.startsWith("video/"))available.put(type,hardware||available.optBoolean(type));
            }
        }
        decoders=available.toString();
        return decoders;
    }
    public String bridge(String op,String arg) {
        try {
            switch(op) {
                case "path":return folder(arg).getAbsolutePath();
                case "appVersion":return updates.installed();
                case "apkVersion":return updates.checkedVersion(new File(arg));
                case "installUpdate":return updates.install();
                case "extractorAsset":extractorAsset();return "";
                case "extractor":return extractor();
                case "document":case "dictate":return documents.pick(op.equals("dictate")?"voice":arg);
                case "finishExport":documents.finishExport(new File(arg));return "";
                case "shared":return shared.getAndSet("");
                case "mediaName":return documents.name(Uri.parse(arg));
                case "googleSaved":return google.remembered();
                case "googleConnect":return google.connect();
                case "googleRemember":google.remember(arg);return "";
                case "googleToken":
                    JSONObject grant = new JSONObject(arg);
                    return google.token(grant.getString("account"),grant.optString("rejected"));
                case "googleForget":google.forget();return "";
                case "googleRevoke":google.revoke(arg);return "";
                case "browserLibrary":return openBrowserLibrary(arg);
                case "state":return PlaybackService.snapshot;
                case "decoders":return decoders();
                case "insets":return pinned?"pinned":insets;
                case "fatal":main.post(()->new AlertDialog.Builder(this).setTitle("No se pudo iniciar").setMessage(arg)
                    .setPositiveButton("Cerrar",(d,w)->finish()).show());return "";
                case "pip":
                    if(!getPackageManager().hasSystemFeature(PackageManager.FEATURE_PICTURE_IN_PICTURE))
                        return "ERROR:Este teléfono no admite ventanas flotantes.";
                     main.post(this::enterPip);return "";
                case "bounds":
                    JSONArray r=new JSONArray(arg);
                    int[] b={r.getInt(0),r.getInt(1),r.getInt(2),r.getInt(3)};
                    main.post(()->{bounds=b;place();});return "";
                case "load":
                    JSONObject load=new JSONObject(arg);
                    main.post(()->{
                        music=load.optBoolean("music");videoActive=true;place();
                        if(Build.VERSION.SDK_INT>=33&&checkSelfPermission(android.Manifest.permission.POST_NOTIFICATIONS)!=PackageManager.PERMISSION_GRANTED
                            && !getPreferences(0).getBoolean("asked-notification",false)){
                            getPreferences(0).edit().putBoolean("asked-notification",true).apply();
                            requestPermissions(new String[]{android.Manifest.permission.POST_NOTIFICATIONS},12);
                        }
                        send(op,arg,true);
                    });return "";
                default:main.post(()->send(op,arg,false));return "";
            }
        } catch(Exception e){return "ERROR:"+(e.getMessage()!=null?e.getMessage():e.toString());}
    }
    private void send(String op,String arg,boolean foreground){
        Intent i=new Intent(this,PlaybackService.class).setAction(op).putExtra("arg",arg);
        if(foreground)startForegroundService(i);
        else if(videoActive || PlaybackService.active!=null)startService(i);
    }
    private String openBrowserLibrary(String section) throws Exception {
        if (!section.equals("channels") && !section.equals("playlists"))
            throw new IllegalArgumentException("Sección de YouTube desconocida");
        // The desktop URL redirects to m.youtube.com, which some browsers hand to the YouTube app.
        Uri target = Uri.parse("https://m.youtube.com/feed/" + section);
        FutureTask<String> launch = new FutureTask<>(() -> {
            // Resolve ordinary HTTPS browsing, not YouTube's verified app links.
            // The selector is for Android only; the browser receives the actual feed URL.
            Intent selector = new Intent(Intent.ACTION_VIEW, Uri.parse("https://"))
                    .addCategory(Intent.CATEGORY_BROWSABLE);
            CustomTabsIntent tab = new CustomTabsIntent.Builder().setShowTitle(true).build();
            tab.intent.setSelector(selector);
            openingBrowser = true;
            try {
                tab.launchUrl(this, target);
                return "";
            } catch (ActivityNotFoundException noBrowser) {
                openingBrowser = false;
                return "ERROR:No se encontró un navegador. Activá o instalá uno para ver tu cuenta.";
            } catch (RuntimeException error) {
                openingBrowser = false;
                throw error;
            }
        });
        runOnUiThread(launch);
        try { return launch.get(10, TimeUnit.SECONDS); }
        finally { launch.cancel(false); }
    }
    void attached(PlaybackService s){
        music=s.music;videoActive=s.player!=null;place();
        if(movie!=null)movie.setPlayer(s.player);
    }
    void detached(){videoActive=false;removeMovie();}
    void style(JSONObject s){
        captionStyle=s;
        if(movie==null||movie.getSubtitleView()==null)return;
        int color=android.graphics.Color.parseColor(s.optString("color","#FFFFFF"));
        movie.getSubtitleView().setStyle(new androidx.media3.ui.CaptionStyleCompat(color,0x66000000,0,
            androidx.media3.ui.CaptionStyleCompat.EDGE_TYPE_OUTLINE,0xff000000,null));
        movie.getSubtitleView().setFractionalTextSize((float)Math.max(.025,Math.min(.13,s.optDouble("size",48)/720.)));
    }
    private void place(){
        if(!videoActive||music||(!pinned&&(bounds[2]<=0||bounds[3]<=0))){removeMovie();return;}
        View decor=getWindow().getDecorView();
        if(decor.getWindowToken()==null){decor.post(this::place);return;}
        int width=pinned?-1:bounds[2],height=pinned?-1:bounds[3],x=pinned?0:bounds[0],y=pinned?0:bounds[1];
        if(movie==null){
            // NativeActivity gives its main buffer to EGL. A child window has its own
            // compositor layer and passes touch through to the controls drawn by egui.
            int flags=WindowManager.LayoutParams.FLAG_NOT_FOCUSABLE|WindowManager.LayoutParams.FLAG_NOT_TOUCHABLE
                    |WindowManager.LayoutParams.FLAG_HARDWARE_ACCELERATED|WindowManager.LayoutParams.FLAG_LAYOUT_IN_SCREEN;
            movieLayout=new WindowManager.LayoutParams(width,height,WindowManager.LayoutParams.TYPE_APPLICATION_PANEL,flags,android.graphics.PixelFormat.OPAQUE);
            movieLayout.token=decor.getWindowToken();movieLayout.gravity=Gravity.TOP|Gravity.LEFT;
            movieLayout.x=x;movieLayout.y=y;movieLayout.setTitle("YT video");
            movie=(PlayerView)getLayoutInflater().inflate(R.layout.movie,null);
            movie.setBackgroundColor(android.graphics.Color.BLACK);
            if(PlaybackService.active!=null)movie.setPlayer(PlaybackService.active.player);
            if(captionStyle!=null)style(captionStyle);
            getWindowManager().addView(movie,movieLayout);
        }else if(movieLayout.x!=x||movieLayout.y!=y||movieLayout.width!=width||movieLayout.height!=height){
            movieLayout.x=x;movieLayout.y=y;movieLayout.width=width;movieLayout.height=height;
            getWindowManager().updateViewLayout(movie,movieLayout);
        }
    }
    private void removeMovie(){
        if(movie!=null){movie.setPlayer(null);getWindowManager().removeViewImmediate(movie);movie=null;movieLayout=null;}
    }
    private PictureInPictureParams params(){
        float aspect=16f/9f;
        PlaybackService service=PlaybackService.active;
        if(service!=null&&service.player!=null){
            androidx.media3.common.VideoSize size=service.player.getVideoSize();
            if(size.height>0&&size.width>0)aspect=size.width*size.pixelWidthHeightRatio/size.height;
        }
        Rational ratio=new Rational(Math.round(1000*Math.max(.419f,Math.min(2.39f,aspect))),1000);
        PictureInPictureParams.Builder b=new PictureInPictureParams.Builder().setAspectRatio(ratio);
        if(Build.VERSION.SDK_INT>=31)b.setSeamlessResizeEnabled(false);
        return b.build();
    }
    public boolean visiblePip(){return enteringPip||pinned||isInPictureInPictureMode();}
    private void enterPip(){
        if(videoActive&&!music&&!visiblePip()&&getPackageManager().hasSystemFeature(PackageManager.FEATURE_PICTURE_IN_PICTURE)){
            enteringPip=true;
            if(!enterPictureInPictureMode(params()))enteringPip=false;
        }
    }
    @Override protected void onResume(){super.onResume();openingBrowser=false;}
    @Override protected void onUserLeaveHint(){super.onUserLeaveHint();if(!openingBrowser&&!google.prompting())enterPip();}
    @Override public void onPictureInPictureModeChanged(boolean pip,Configuration c){
        super.onPictureInPictureModeChanged(pip,c);pinned=pip;enteringPip=false;place();
    }
    @Override public void onBackPressed(){if(!isTaskRoot())super.onBackPressed();else {if(videoActive&&!music)enterPip();else moveTaskToBack(true);}}
    @Override protected void onActivityResult(int req,int res,Intent data){
        super.onActivityResult(req,res,data);
        if(req==AppUpdates.ALLOW_INSTALL)updates.afterPermission();
        else if(!google.result(req,res,data))documents.result(req,res,data);
    }
    @Override protected void onDestroy(){google.close();documents.close();removeMovie();if(current.get()==this)current.clear();super.onDestroy();}
}
