// C interface to the VoiceBuddy Cloud client (crates/voice-buddy-ffi).
// Every call blocks until the service answers: call it off the main thread.
// Release each returned text with vb_string_free.
#pragma once

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

typedef enum VBStatus {
    VBStatusOk = 0,
    VBStatusConnection = 1,
    VBStatusTimedOut = 2,
    VBStatusRejected = 3,  // The service refused this identity.
    VBStatusService = 4,
    VBStatusInternal = 5,
    VBStatusInvalid = 6,   // The configuration can't be used.
} VBStatus;

typedef struct VBResult {
    VBStatus status;
    int64_t code;  // The service's code for Rejected and Service.
    char *text;    // Configuration, transcript, words heard, or a message.
} VBResult;

typedef struct VBOptions {
    bool polish;
    bool traditional;
    bool paragraph;
    bool reduce_redundancy;
} VBOptions;

typedef struct VBCanceller VBCanceller;
typedef struct VBSession VBSession;

typedef struct VBBytes {
    uint8_t *data;
    size_t length;
} VBBytes;

// Called on the transcribing thread; text is valid only during the call.
typedef void (*VBUpdate)(void *context, const char *text, bool polishing);

VBResult vb_parse(const uint8_t *bytes, size_t length, VBOptions *options);
VBResult vb_register(const VBCanceller *cancel);
VBResult vb_check(const uint8_t *bytes, size_t length);
VBResult vb_transcribe(const uint8_t *bytes, size_t length, VBOptions options,
                       const float *samples, size_t count, const VBCanceller *cancel,
                       VBUpdate update, void *context);

// A recording streamed as it is heard, for its live words; freeing it ends the session.
VBSession *vb_session_start(const uint8_t *bytes, size_t length, VBOptions options);
void vb_session_feed(VBSession *session, const float *samples, size_t count);
char *vb_session_take_text(VBSession *session);  // NULL when unchanged
bool vb_session_failed(const VBSession *session);
void vb_session_free(VBSession *session);

// 16 kHz mono samples as Ogg Opus (24 kbps), GPT dictation's upload format.
VBBytes vb_ogg_opus(const float *samples, size_t count);
void vb_bytes_free(VBBytes bytes);

VBCanceller *vb_canceller_new(void);
void vb_canceller_cancel(const VBCanceller *cancel);
void vb_canceller_free(VBCanceller *cancel);
void vb_string_free(char *text);
