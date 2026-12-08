package org.escritorio.yt;

import android.app.*;
import android.content.*;
import android.database.sqlite.SQLiteDatabase;
import android.media.MediaMetadata;
import android.media.session.MediaSession;
import android.media.session.PlaybackState;
import android.net.Uri;
import android.os.*;
import androidx.media3.common.*;
import androidx.media3.datasource.*;
import androidx.media3.exoplayer.*;
import androidx.media3.exoplayer.source.*;
import org.json.*;
import java.io.File;
import java.util.*;
import java.util.concurrent.*;

public final class PlaybackService extends Service {
    static volatile PlaybackService active;
    static volatile String snapshot="{}";
    ExoPlayer player;
    boolean music;
    private MediaSession session;
    private JSONObject source;
    private long serial,lastWrite;
    private int latestStart;
    private int lastState=-1;
    private boolean lastPlaying;
    private String error="";
    private static final int ID=38;
    private static final String CHANNEL="playback";
    private final Handler handler=new Handler(Looper.getMainLooper());
    private final ExecutorService dbWriter=Executors.newSingleThreadExecutor();
    private final Runnable pulse=new Runnable(){@Override public void run(){
        publish();
        if(player!=null&&player.isPlaying())handler.postDelayed(this,music?1000:750);
    }};
    @Override public void onCreate(){
        super.onCreate();
        active=this;
        NotificationChannel channel=new NotificationChannel(CHANNEL,"Reproducción",NotificationManager.IMPORTANCE_LOW);
        channel.setSound(null,null);
        getSystemService(NotificationManager.class).createNotificationChannel(channel);
        session=new MediaSession(this,"YT Escritorio");
        session.setCallback(new MediaSession.Callback(){
            @Override public void onPlay(){if(player!=null)player.play();}
            @Override public void onPause(){if(player!=null)player.pause();}
            @Override public void onSeekTo(long ms){if(player!=null)player.seekTo(ms);}
            @Override public void onStop(){finishPlayback();}
        });
        session.setSessionActivity(openApp());session.setActive(true);
    }
    private PendingIntent openApp(){
        return PendingIntent.getActivity(this,1,new Intent(this,MainActivity.class)
            .setFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP|Intent.FLAG_ACTIVITY_CLEAR_TOP),PendingIntent.FLAG_IMMUTABLE|PendingIntent.FLAG_UPDATE_CURRENT);
    }
    private PendingIntent action(String op,int id){
        return PendingIntent.getService(this,id,new Intent(this,PlaybackService.class).setAction(op),PendingIntent.FLAG_IMMUTABLE);
    }
    private String title(){return source!=null?source.optJSONObject("card").optString("title","YT Escritorio"):"YT Escritorio";}
    private Notification notification(){
        boolean play=player!=null&&player.getPlayWhenReady()&&player.getPlaybackState()!=Player.STATE_ENDED;
        return new Notification.Builder(this,CHANNEL).setSmallIcon(R.drawable.icon).setContentTitle(title())
            .setContentText(music?"Modo música":"Video").setContentIntent(openApp()).setOnlyAlertOnce(true)
            .setVisibility(Notification.VISIBILITY_PUBLIC).setShowWhen(false).setOngoing(play)
            .addAction(new Notification.Action.Builder(play?android.R.drawable.ic_media_pause:android.R.drawable.ic_media_play,
                play?"Pausar":"Reproducir",action("toggle",2)).build())
            .addAction(new Notification.Action.Builder(android.R.drawable.ic_menu_close_clear_cancel,"Cerrar",action("quit",3)).build())
            .setStyle(new Notification.MediaStyle().setMediaSession(session.getSessionToken()).setShowActionsInCompactView(0,1)).build();
    }
    @Override public int onStartCommand(Intent i,int flags,int startId){
        latestStart=startId;
        if(i==null||i.getAction()==null)return START_NOT_STICKY;
        String op=i.getAction(),arg=i.getStringExtra("arg");
        if(arg==null)arg="";
        try{
            if(op.equals("load")){
                startForeground(ID,notification());
                load(new JSONObject(arg));return START_NOT_STICKY;
            }
            if(player==null){stopSelf(startId);return START_NOT_STICKY;}
            switch(op){
                case "quit":finishPlayback();break;
                case "stop":if(Long.parseLong(arg)==serial)finishPlayback();break;
                case "pause":if(player!=null)player.pause();break;
                case "toggle":if(player.getPlayWhenReady())player.pause();else{if(player.getPlaybackState()==Player.STATE_ENDED)player.seekTo(0);player.play();}break;
                case "volume":player.setVolume(Float.parseFloat(arg)/100f);break;
                case "seek":player.seekTo(Math.max(0,Math.round(Double.parseDouble(arg)*1000)));break;
                case "speed":player.setPlaybackSpeed(Float.parseFloat(arg));break;
                case "style":MainActivity screen=MainActivity.current.get();if(screen!=null)screen.style(new JSONObject(arg));break;
                case "caption":
                    source.put("caption",arg);
                    prepare(player.getCurrentPosition(),player.getPlayWhenReady());
                    break;
            }
            publish();
        }catch(Exception e){error=e.toString();publish();}
        return START_NOT_STICKY;
    }
    private void load(JSONObject data)throws Exception{
        releasePlayer();
        source=data;serial=data.getLong("serial");music=data.getBoolean("music");error="";lastState=-1;lastWrite=0;
        DefaultLoadControl buffer=new DefaultLoadControl.Builder().setBufferDurationsMs(3500,music?10000:14000,800,1500)
            .setTargetBufferBytes(music?2*1024*1024:16*1024*1024).setPrioritizeTimeOverSizeThresholds(false).build();
        player=new ExoPlayer.Builder(this).setLoadControl(buffer).build();
        player.setAudioAttributes(new AudioAttributes.Builder().setUsage(C.USAGE_MEDIA).setContentType(music?C.AUDIO_CONTENT_TYPE_MUSIC:C.AUDIO_CONTENT_TYPE_MOVIE).build(),true);
        player.setHandleAudioBecomingNoisy(true);player.setWakeMode(C.WAKE_MODE_LOCAL);
        player.setTrackSelectionParameters(player.getTrackSelectionParameters().buildUpon().setTrackTypeDisabled(C.TRACK_TYPE_VIDEO,music).build());
        player.setPlaybackSpeed((float)data.optDouble("speed",1));
        player.setVolume((float)data.optDouble("volume",100)/100f);
        player.addListener(new Player.Listener(){
            @Override public void onEvents(Player p,Player.Events events){
                publish();
                if(events.contains(Player.EVENT_IS_PLAYING_CHANGED)){
                    handler.removeCallbacks(pulse);
                    if(p.isPlaying())handler.post(pulse);
                }
            }
            @Override public void onPlayerError(PlaybackException e){
                Throwable t=e;StringBuilder msg=new StringBuilder(e.getErrorCodeName());
                while(t!=null){if(t.getMessage()!=null)msg.append(": ").append(t.getMessage());t=t.getCause();}error=msg.toString();publish();
            }
        });
        session.setMetadata(new MediaMetadata.Builder().putString(MediaMetadata.METADATA_KEY_TITLE,title())
            .putString(MediaMetadata.METADATA_KEY_ARTIST,data.getJSONObject("card").optString("channel")).build());
        prepare(Math.round(data.optDouble("start",0)*1000),!data.optBoolean("paused"));
        MainActivity a=MainActivity.current.get();if(a!=null){a.attached(this);a.style(data);}
        handler.removeCallbacks(pulse);handler.post(pulse);
    }
    private void prepare(long start,boolean play)throws Exception{
        DefaultHttpDataSource.Factory http=new DefaultHttpDataSource.Factory().setAllowCrossProtocolRedirects(true)
            .setConnectTimeoutMs(12000).setReadTimeoutMs(18000);
        JSONObject headers=source.optJSONObject("headers");
        if(headers!=null){Map<String,String> values=new HashMap<>();for(Iterator<String> it=headers.keys();it.hasNext();){
            String k=it.next();values.put(k,headers.getString(k));}http.setDefaultRequestProperties(values);}
        DefaultMediaSourceFactory factory=new DefaultMediaSourceFactory(new DefaultDataSource.Factory(this,http));
        String url=source.getString("url");
        MediaItem.Builder item=new MediaItem.Builder().setUri(url.startsWith("/")?Uri.fromFile(new File(url)):Uri.parse(url));
        if(source.optBoolean("hls"))item.setMimeType(MimeTypes.APPLICATION_M3U8);
        String caption=source.optString("caption","");
        if(!music&&!caption.isEmpty()&&!source.isNull("caption")){
            MediaItem.SubtitleConfiguration sub=new MediaItem.SubtitleConfiguration.Builder(Uri.parse(caption))
                .setMimeType(MimeTypes.TEXT_VTT).setSelectionFlags(C.SELECTION_FLAG_DEFAULT).build();
            item.setSubtitleConfigurations(Collections.singletonList(sub));
        }
        MediaSource media=factory.createMediaSource(item.build());
        if(!music&&!source.isNull("audio")&&!source.optString("audio").isEmpty()){
            media=new MergingMediaSource(true,media,factory.createMediaSource(MediaItem.fromUri(source.getString("audio"))));
        }
        player.setMediaSource(media,start);player.prepare();player.setPlayWhenReady(play);
    }
    private void publish(){
        if(player==null||source==null)return;
        try{
            int state=player.getPlaybackState();boolean playing=player.getPlayWhenReady();
            boolean ready=state==Player.STATE_READY,ended=state==Player.STATE_ENDED;
            if(ready&&!music&&source.has("hls")&&!player.getCurrentTracks().isTypeSelected(C.TRACK_TYPE_VIDEO))
                error="El teléfono no pudo decodificar la pista de video. Probá otra calidad o el modo música.";
            long pos=player.getCurrentPosition(),duration=Math.max(0,player.getDuration());
            snapshot=new JSONObject().put("serial",serial).put("pos",pos/1000.).put("duration",duration/1000.)
                .put("paused",!playing).put("ready",ready).put("ended",ended).put("error",error).put("volume",player.getVolume()*100.).toString();
            if(state!=lastState||playing!=lastPlaying){
                lastState=state;lastPlaying=playing;
                int status=ended?PlaybackState.STATE_STOPPED:!error.isEmpty()?PlaybackState.STATE_ERROR:
                    !ready?PlaybackState.STATE_BUFFERING:playing?PlaybackState.STATE_PLAYING:PlaybackState.STATE_PAUSED;
                session.setPlaybackState(new PlaybackState.Builder().setActions(PlaybackState.ACTION_PLAY|PlaybackState.ACTION_PAUSE|
                    PlaybackState.ACTION_PLAY_PAUSE|PlaybackState.ACTION_SEEK_TO|PlaybackState.ACTION_STOP)
                    .setState(status,pos,playing?player.getPlaybackParameters().speed:0).build());
                getSystemService(NotificationManager.class).notify(ID,notification());
                if(!playing||ended)save();
            }
            if(ready&&playing&&SystemClock.elapsedRealtime()-lastWrite>=5000)save();
        }catch(Exception e){android.util.Log.e("YTPlayback","Estado",e);}
    }
    private void save(){
        if(player==null||source==null||!source.optBoolean("history")||player.getCurrentPosition()<=0)return;
        lastWrite=SystemClock.elapsedRealtime();
        JSONObject card=source.optJSONObject("card");String id=card.optString("id"),data=card.toString();
        double pos=player.getCurrentPosition()/1000.,dur=Math.max(0,player.getDuration())/1000.;
        File path=new File(getFilesDir(),"biblioteca.sqlite3");
        dbWriter.execute(()->{
            try(SQLiteDatabase db=SQLiteDatabase.openDatabase(path.getPath(),null,SQLiteDatabase.OPEN_READWRITE|SQLiteDatabase.ENABLE_WRITE_AHEAD_LOGGING)){
                db.beginTransactionNonExclusive();
                try{
                    db.execSQL("INSERT OR IGNORE INTO videos(id,data) VALUES (?,?)",new Object[]{id,data});
                    db.execSQL("INSERT OR REPLACE INTO history(video_id,position,duration,watched) VALUES (?,?,?,CAST(strftime('%s','now') AS INTEGER))",new Object[]{id,pos,dur});
                    db.setTransactionSuccessful();
                }finally{db.endTransaction();}
            }catch(Exception e){android.util.Log.w("YTPlayback","No se guardó el avance",e);}
        });
    }
    private void releasePlayer(){
        handler.removeCallbacks(pulse);
        if(player!=null){save();ExoPlayer old=player;player=null;old.release();}
    }
    private void finishPlayback(){
        releasePlayer();MainActivity a=MainActivity.current.get();if(a!=null)a.detached();
        snapshot="{\"serial\":"+serial+",\"stopped\":true}";
        stopForeground(STOP_FOREGROUND_REMOVE);stopSelf(latestStart);
    }
    @Override public void onTaskRemoved(Intent root){if(player==null||!player.getPlayWhenReady())finishPlayback();super.onTaskRemoved(root);}
    @Override public void onDestroy(){
        releasePlayer();session.release();dbWriter.shutdown();
        if(active==this){
            active=null;
            MainActivity a=MainActivity.current.get();if(a!=null)a.detached();
        }
        super.onDestroy();
    }
    @Override public IBinder onBind(Intent i){return null;}
}
