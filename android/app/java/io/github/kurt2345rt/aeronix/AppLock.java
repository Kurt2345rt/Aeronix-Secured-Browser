package io.github.kurt2345rt.aeronix;

import android.app.Activity;
import android.app.KeyguardManager;
import android.hardware.biometrics.BiometricManager;
import android.hardware.biometrics.BiometricPrompt;
import android.os.Build;
import android.os.CancellationSignal;

/** Asks Android to check it is really the owner: fingerprint, face, PIN or pattern. */
final class AppLock {
    /** False until the phone has a screen lock of its own. */
    static boolean possible(Activity activity) {
        return activity.getSystemService(KeyguardManager.class).isDeviceSecure();
    }

    /** For opening the app. */
    static void ask(Activity activity, String title, Runnable passed, Runnable failed) {
        prompt(activity, title, false, passed, failed);
    }

    /** For passwords: only the strong kinds of check, which are the ones that open the key. */
    static void askStrong(Activity activity, String title, Runnable passed) {
        prompt(activity, title, true, passed, () -> { });
    }

    private static void prompt(Activity activity, String title, boolean strong, Runnable passed, Runnable failed) {
        BiometricPrompt.Builder builder = new BiometricPrompt.Builder(activity).setTitle(title);
        if (Build.VERSION.SDK_INT >= 30) {
            int biometric = strong ? BiometricManager.Authenticators.BIOMETRIC_STRONG : BiometricManager.Authenticators.BIOMETRIC_WEAK;
            builder.setAllowedAuthenticators(biometric | BiometricManager.Authenticators.DEVICE_CREDENTIAL);
        } else {
            allowPinOnAndroid10(builder);
        }
        builder.build().authenticate(new CancellationSignal(), activity.getMainExecutor(), new BiometricPrompt.AuthenticationCallback() {
            @Override
            public void onAuthenticationSucceeded(BiometricPrompt.AuthenticationResult result) {
                passed.run();
            }

            @Override
            public void onAuthenticationError(int code, CharSequence message) {
                failed.run();
            }
        });
    }

    @SuppressWarnings("deprecation")
    private static void allowPinOnAndroid10(BiometricPrompt.Builder builder) {
        builder.setDeviceCredentialAllowed(true);
    }
}
