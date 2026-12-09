package org.escritorio.yt;

import android.accounts.Account;
import android.accounts.AccountManager;
import android.app.Activity;
import android.content.Context;
import android.content.Intent;
import android.content.IntentSender;
import android.content.SharedPreferences;
import com.google.android.gms.auth.api.identity.AuthorizationClient;
import com.google.android.gms.auth.api.identity.AuthorizationRequest;
import com.google.android.gms.auth.api.identity.AuthorizationResult;
import com.google.android.gms.auth.api.identity.ClearTokenRequest;
import com.google.android.gms.auth.api.identity.Identity;
import com.google.android.gms.auth.api.identity.RevokeAccessRequest;
import com.google.android.gms.common.ConnectionResult;
import com.google.android.gms.common.GoogleApiAvailabilityLight;
import com.google.android.gms.common.api.ApiException;
import com.google.android.gms.common.api.CommonStatusCodes;
import com.google.android.gms.common.api.Scope;
import com.google.android.gms.tasks.Task;
import com.google.android.gms.tasks.Tasks;
import java.util.Collections;
import java.util.List;
import java.util.concurrent.CompletableFuture;
import java.util.concurrent.ExecutionException;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.TimeoutException;
import java.util.concurrent.atomic.AtomicInteger;
import org.json.JSONObject;

/** The system selects the account; Google Play services owns consent and the token cache. */
final class GoogleSession {
    private static final String YOUTUBE = "https://www.googleapis.com/auth/youtube.force-ssl";
    private static final List<Scope> SCOPES = Collections.singletonList(new Scope(YOUTUBE));
    private static final AtomicInteger NEXT_REQUEST = new AtomicInteger(8000);
    private final Activity activity;
    private CompletableFuture<Intent> pending;
    private int pendingCode;
    private boolean closed;

    GoogleSession(Activity activity) { this.activity = activity; }

    private SharedPreferences preferences() {
        return activity.getSharedPreferences("youtube-google", Context.MODE_PRIVATE);
    }

    String remembered() { return preferences().getString("account", ""); }

    void remember(String name) { preferences().edit().putString("account", name).apply(); }

    void forget() { preferences().edit().remove("account").apply(); }

    private AuthorizationClient client() {
        int status = GoogleApiAvailabilityLight.getInstance().isGooglePlayServicesAvailable(activity);
        if (status != ConnectionResult.SUCCESS)
            throw new IllegalStateException("Para conectar tu cuenta necesitás Servicios de Google Play instalados, activos y actualizados.");
        return Identity.getAuthorizationClient(activity);
    }

    // Called from a Rust blocking worker, never from the Activity or drawing thread.
    String connect() throws Exception {
        AuthorizationClient client = client();
        Intent picker = AccountManager.newChooseAccountIntent(null, null, new String[]{"com.google"},
                null, null, null, null);
        Intent selected = prompt(code -> activity.startActivityForResult(picker, code));
        if (selected == null) return "";
        String name = selected.getStringExtra(AccountManager.KEY_ACCOUNT_NAME);
        if (name == null || name.isEmpty() ||
                !"com.google".equals(selected.getStringExtra(AccountManager.KEY_ACCOUNT_TYPE)))
            throw new IllegalStateException("No se seleccionó una cuenta de Google.");
        String token = authorize(client, name, true);
        return token == null ? "" : new JSONObject().put("account", name).put("token", token).toString();
    }

    String token(String name, String rejected) throws Exception {
        if (name.isEmpty() || !name.equals(remembered()))
            throw new IllegalStateException("La cuenta ya no está conectada.");
        AuthorizationClient client = client();
        if (!rejected.isEmpty())
            await(client.clearToken(ClearTokenRequest.builder().setToken(rejected).build()));
        return authorize(client, name, false);
    }

    void revoke(String name) throws Exception {
        await(client().revokeAccess(RevokeAccessRequest.builder()
                .setAccount(new Account(name, "com.google")).setScopes(SCOPES).build()));
    }

    private String authorize(AuthorizationClient client, String name, boolean interactive) throws Exception {
        AuthorizationRequest request = AuthorizationRequest.builder()
                .setAccount(new Account(name, "com.google")).setRequestedScopes(SCOPES).build();
        AuthorizationResult result = await(client.authorize(request));
        if (result.hasResolution()) {
            if (!interactive)
                throw new IllegalStateException("Google necesita tu permiso otra vez. Volvé a conectar la cuenta.");
            IntentSender sender = result.getPendingIntent().getIntentSender();
            Intent response = prompt(code -> activity.startIntentSenderForResult(sender, code, null, 0, 0, 0));
            if (response == null) return null;
            try { result = client.getAuthorizationResultFromIntent(response); }
            catch (ApiException e) { throw googleError(e); }
        }
        String token = result.getAccessToken();
        if (token == null || token.isEmpty() || !result.getGrantedScopes().contains(YOUTUBE))
            throw new IllegalStateException("Google no concedió el permiso para usar tu cuenta de YouTube.");
        return token;
    }

    private static IllegalStateException googleError(Throwable error) {
        if (error instanceof ApiException) {
            switch (((ApiException)error).getStatusCode()) {
                case CommonStatusCodes.DEVELOPER_ERROR:
                    return new IllegalStateException("Google todavía no habilitó esta versión de YT Escritorio. No tenés que configurar nada en tu teléfono.");
                case CommonStatusCodes.NETWORK_ERROR:
                    return new IllegalStateException("No se pudo contactar con Google. Revisá tu conexión y volvé a intentar.");
                case CommonStatusCodes.CANCELED:
                    return new IllegalStateException("Se canceló la conexión con Google.");
            }
        }
        return new IllegalStateException("Google no pudo autorizar esta cuenta para YT Escritorio.");
    }

    private static <T> T await(Task<T> task) throws Exception {
        try { return Tasks.await(task, 40, TimeUnit.SECONDS); }
        catch (ExecutionException e) { throw googleError(e.getCause()); }
        catch (TimeoutException e) { throw new IllegalStateException("Google tardó en responder. Volvé a intentarlo."); }
    }

    private interface Launch { void start(int code) throws IntentSender.SendIntentException; }

    private Intent prompt(Launch launch) throws Exception {
        CompletableFuture<Intent> answer = new CompletableFuture<>();
        int code = NEXT_REQUEST.getAndUpdate(i -> i >= 16000 ? 8000 : i + 1);
        synchronized (this) {
            if (closed || pending != null) throw new IllegalStateException("No se puede abrir el selector ahora.");
            pending = answer;
            pendingCode = code;
        }
        try {
            activity.runOnUiThread(() -> {
                if (answer.isDone()) return;
                try { launch.start(code); }
                catch (Exception e) { answer.completeExceptionally(e); }
            });
            return answer.get(5, TimeUnit.MINUTES);
        } catch (TimeoutException e) {
            throw new IllegalStateException("Venció el tiempo para conectar la cuenta. Volvé a intentarlo.");
        } finally {
            synchronized (this) { pending = null; }
            answer.cancel(false);
        }
    }

    synchronized boolean prompting() { return pending != null; }

    synchronized boolean result(int code, int status, Intent data) {
        if (pending == null || code != pendingCode) return false;
        pending.complete(status == Activity.RESULT_OK ? data : null);
        return true;
    }

    synchronized void close() {
        closed = true;
        if (pending != null) pending.complete(null);
    }
}
