package org.escritorio.yt;

import android.content.Intent;
import android.content.pm.PackageInfo;
import android.content.pm.PackageManager;
import android.net.Uri;
import android.os.Build;
import android.provider.Settings;
import androidx.core.content.FileProvider;
import java.io.File;
import java.io.IOException;
import java.util.Arrays;
import java.util.concurrent.FutureTask;
import java.util.concurrent.TimeUnit;

final class AppUpdates {
    static final int ALLOW_INSTALL = 7401;
    private final MainActivity activity;

    AppUpdates(MainActivity activity) { this.activity = activity; }

    String installed() throws PackageManager.NameNotFoundException {
        return activity.getPackageManager().getPackageInfo(activity.getPackageName(), 0).versionName;
    }

    private File directory() { return new File(activity.getCacheDir(), "actualizaciones"); }
    private File apk() { return new File(directory(), "actualizacion.apk"); }

    @SuppressWarnings("deprecation")
    String checkedVersion(File file) throws Exception {
        if (!directory().getCanonicalFile().equals(file.getCanonicalFile().getParentFile()))
            throw new IOException("El APK no está en la carpeta de actualizaciones.");
        PackageManager pm = activity.getPackageManager();
        PackageInfo candidate = pm.getPackageArchiveInfo(file.getAbsolutePath(), PackageManager.GET_SIGNATURES);
        PackageInfo own = pm.getPackageInfo(activity.getPackageName(), PackageManager.GET_SIGNATURES);
        if (candidate == null || !own.packageName.equals(candidate.packageName)
                || candidate.signatures == null || candidate.signatures.length == 0
                || !Arrays.equals(own.signatures, candidate.signatures))
            throw new IOException("El APK no tiene la firma de esta instalación de YT Escritorio.");
        long oldCode = Build.VERSION.SDK_INT >= 28 ? own.getLongVersionCode() : own.versionCode;
        long newCode = Build.VERSION.SDK_INT >= 28 ? candidate.getLongVersionCode() : candidate.versionCode;
        if (newCode <= oldCode) throw new IOException("El APK no es más reciente que la app instalada.");
        return candidate.versionName;
    }

    String install() throws Exception {
        checkedVersion(apk());
        FutureTask<String> start = new FutureTask<>(() -> {
            if (activity.getPackageManager().canRequestPackageInstalls()) {
                showInstaller();
            } else {
                Intent settings = new Intent(Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES,
                        Uri.parse("package:" + activity.getPackageName()));
                activity.startActivityForResult(settings.addFlags(Intent.FLAG_ACTIVITY_NO_USER_ACTION), ALLOW_INSTALL);
            }
            return "";
        });
        activity.runOnUiThread(start);
        try { return start.get(10, TimeUnit.SECONDS); }
        finally { start.cancel(false); }
    }

    void afterPermission() {
        if (activity.getPackageManager().canRequestPackageInstalls() && apk().isFile()) {
            try { showInstaller(); }
            catch (RuntimeException e) {
                android.widget.Toast.makeText(activity, "Android no pudo abrir el instalador.", android.widget.Toast.LENGTH_LONG).show();
            }
        }
    }

    private void showInstaller() {
        Uri uri = FileProvider.getUriForFile(activity, activity.getPackageName() + ".updates", apk());
        Intent install = new Intent(Intent.ACTION_VIEW)
                .setDataAndType(uri, "application/vnd.android.package-archive")
                .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION | Intent.FLAG_ACTIVITY_NO_USER_ACTION);
        activity.startActivity(install);
    }
}
