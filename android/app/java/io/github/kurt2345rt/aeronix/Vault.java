package io.github.kurt2345rt.aeronix;

import android.content.Context;
import android.os.Build;
import android.security.keystore.KeyGenParameterSpec;
import android.security.keystore.KeyPermanentlyInvalidatedException;
import android.security.keystore.KeyProperties;
import android.util.Base64;

import org.json.JSONArray;
import org.json.JSONException;
import org.json.JSONObject;

import java.io.File;
import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.StandardCopyOption;
import java.security.GeneralSecurityException;
import java.security.KeyStore;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;
import java.util.UUID;

import javax.crypto.Cipher;
import javax.crypto.KeyGenerator;
import javax.crypto.SecretKey;
import javax.crypto.spec.GCMParameterSpec;

/**
 * Saved passwords. Usernames and passwords are encrypted with AES-256-GCM, using a key that is made
 * inside Android's key store, can never be read out of it, and works only for a few seconds after
 * the owner proves who they are. Each secret is tied to its website, so moving one to another
 * website's entry in the file makes it unreadable.
 */
final class Vault {
    private static final String ALIAS = "aeronix-passwords";
    private static final int SECONDS = 15;
    private static final int IV = 12;

    static final class Entry {
        final String id;
        /** The exact origin, such as https://example.com */
        final String site;
        private final byte[] user;
        private final byte[] password;

        private Entry(String id, String site, byte[] user, byte[] password) {
            this.id = id;
            this.site = site;
            this.user = user;
            this.password = password;
        }
    }

    private final File file;

    Vault(Context context) {
        file = new File(context.getFilesDir(), "passwords");
    }

    List<Entry> all() {
        List<Entry> out = new ArrayList<>();
        try {
            JSONArray list = new JSONArray(new String(Files.readAllBytes(file.toPath()), StandardCharsets.UTF_8));
            for (int i = 0; i < list.length(); i++) {
                JSONObject one = list.getJSONObject(i);
                out.add(new Entry(one.getString("id"), one.getString("site"),
                        Base64.decode(one.getString("u"), Base64.NO_WRAP), Base64.decode(one.getString("p"), Base64.NO_WRAP)));
            }
        } catch (IOException | JSONException | IllegalArgumentException e) {
            out.clear();
        }
        return out;
    }

    List<Entry> forSite(String site) {
        List<Entry> out = all();
        out.removeIf(e -> !e.site.equals(site));
        return out;
    }

    private void write(List<Entry> entries) throws IOException {
        JSONArray list = new JSONArray();
        try {
            for (Entry e : entries) {
                list.put(new JSONObject().put("id", e.id).put("site", e.site)
                        .put("u", Base64.encodeToString(e.user, Base64.NO_WRAP))
                        .put("p", Base64.encodeToString(e.password, Base64.NO_WRAP)));
            }
        } catch (JSONException e) {
            throw new IOException(e);
        }
        File fresh = new File(file.getPath() + ".new");
        Files.write(fresh.toPath(), list.toString().getBytes(StandardCharsets.UTF_8));
        Files.move(fresh.toPath(), file.toPath(), StandardCopyOption.REPLACE_EXISTING);
    }

    // The calls below work only just after AppLock.askStrong succeeded.

    String user(Entry entry) throws GeneralSecurityException, IOException {
        return open(entry.user, entry.site, "user");
    }

    String password(Entry entry) throws GeneralSecurityException, IOException {
        return open(entry.password, entry.site, "password");
    }

    /** Adds a password, or replaces the one saved for the same website and username. */
    void save(String site, String user, String password) throws GeneralSecurityException, IOException {
        List<Entry> entries = all();
        try {
            for (int i = entries.size() - 1; i >= 0; i--) {
                if (entries.get(i).site.equals(site) && user(entries.get(i)).equals(user)) entries.remove(i);
            }
            entries.add(0, new Entry(UUID.randomUUID().toString(), site, seal(user, site, "user"), seal(password, site, "password")));
        } catch (KeyPermanentlyInvalidatedException gone) {
            // The screen lock was removed since: the old entries can never be read again.
            erase();
            entries.clear();
            entries.add(new Entry(UUID.randomUUID().toString(), site, seal(user, site, "user"), seal(password, site, "password")));
        }
        write(entries);
    }

    void delete(String id) throws IOException {
        List<Entry> entries = all();
        entries.removeIf(e -> e.id.equals(id));
        write(entries);
    }

    /** Throws away every saved password and the key. */
    void erase() throws GeneralSecurityException, IOException {
        KeyStore store = KeyStore.getInstance("AndroidKeyStore");
        store.load(null);
        store.deleteEntry(ALIAS);
        Files.deleteIfExists(file.toPath());
    }

    private static SecretKey key() throws GeneralSecurityException, IOException {
        KeyStore store = KeyStore.getInstance("AndroidKeyStore");
        store.load(null);
        if (store.containsAlias(ALIAS)) return (SecretKey) store.getKey(ALIAS, null);
        KeyGenParameterSpec.Builder spec = new KeyGenParameterSpec.Builder(ALIAS, KeyProperties.PURPOSE_ENCRYPT | KeyProperties.PURPOSE_DECRYPT)
                .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
                .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
                .setKeySize(256)
                .setUserAuthenticationRequired(true);
        if (Build.VERSION.SDK_INT >= 30) {
            spec.setUserAuthenticationParameters(SECONDS, KeyProperties.AUTH_BIOMETRIC_STRONG | KeyProperties.AUTH_DEVICE_CREDENTIAL);
        } else {
            validityOnAndroid10(spec);
        }
        KeyGenerator maker = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, "AndroidKeyStore");
        maker.init(spec.build());
        return maker.generateKey();
    }

    @SuppressWarnings("deprecation")
    private static void validityOnAndroid10(KeyGenParameterSpec.Builder spec) {
        spec.setUserAuthenticationValidityDurationSeconds(SECONDS);
    }

    private static byte[] bound(String site, String what) {
        return (site + "\n" + what).getBytes(StandardCharsets.UTF_8);
    }

    private static byte[] seal(String text, String site, String what) throws GeneralSecurityException, IOException {
        Cipher cipher = Cipher.getInstance("AES/GCM/NoPadding");
        cipher.init(Cipher.ENCRYPT_MODE, key()); // the key store picks a new random IV
        cipher.updateAAD(bound(site, what));
        byte[] secret = cipher.doFinal(text.getBytes(StandardCharsets.UTF_8));
        byte[] iv = cipher.getIV();
        byte[] out = Arrays.copyOf(iv, iv.length + secret.length);
        System.arraycopy(secret, 0, out, iv.length, secret.length);
        return out;
    }

    private static String open(byte[] sealed, String site, String what) throws GeneralSecurityException, IOException {
        Cipher cipher = Cipher.getInstance("AES/GCM/NoPadding");
        cipher.init(Cipher.DECRYPT_MODE, key(), new GCMParameterSpec(128, sealed, 0, IV));
        cipher.updateAAD(bound(site, what));
        return new String(cipher.doFinal(sealed, IV, sealed.length - IV), StandardCharsets.UTF_8);
    }
}
