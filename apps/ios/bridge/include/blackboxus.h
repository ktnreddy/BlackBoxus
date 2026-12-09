// The BlackBoxus iPhone app's way into the shared Rust code
// (apps/ios/bridge). Strings are UTF-8 and NUL-terminated.

#ifndef BLACKBOXUS_H
#define BLACKBOXUS_H

#include <stdbool.h>
#include <stdint.h>

// What the device says about Face ID or Touch ID: BB_FACE_ID or
// BB_TOUCH_ID, with BB_BIOMETRY_AVAILABLE when set up for this app, or
// BB_BIOMETRY_SETUP_NEEDED when no face, fingers or passcode are set up.
#define BB_TOUCH_ID 1
#define BB_FACE_ID 2
#define BB_BIOMETRY_AVAILABLE 4
#define BB_BIOMETRY_SETUP_NEEDED 8

// What only the app can do, called from any thread.
typedef struct {
    // Passed back to every function below.
    void *context;
    // Something changed: an event's name and its JSON.
    void (*on_event)(void *context, const char *name, const char *payload);
    // Copies a secret to the clipboard, local only, expiring after 30
    // seconds. Returns whether it was copied.
    bool (*copy_secret)(void *context, const char *text, uint32_t seconds);
    // The BB_ flags above.
    int32_t (*biometry)(void *context);
} BBPlatform;

// Starts the Rust side on data_dir, once per process.
bool blackboxus_start(const char *data_dir, BBPlatform platform);

// Runs a command with its arguments (a JSON object) and answers
// {"ok": value} or {"error": {"code", "message"}}. Blocks: call it off the
// main thread. Free the answer with blackboxus_free.
char *blackboxus_invoke(const char *command, const char *args);

// Frees an answer from blackboxus_invoke.
void blackboxus_free(char *answer);

#endif
