package io.github.kurt2345rt.aeronix;

/** The private tabs: the same browser, in its own process, keeping nothing. */
public final class PrivateActivity extends MainActivity {
    @Override
    boolean isPrivate() {
        return true;
    }
}
