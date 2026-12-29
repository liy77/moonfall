#ifndef MOONFALL_IOS_SPEECH_H
#define MOONFALL_IOS_SPEECH_H
#include <stdint.h>
#ifdef __cplusplus
extern "C" {
#endif

// Copies UTF-8 before returning. Speed 0 normal, 1 fast, 2 slow.
// Language 0 pt-BR, 1 en-US. Empty input returns 0. A new reading
// replaces the current one. Only the latest reports UINativeApp_Post
// (1 finished, 0 interrupted). Both calls are safe on the program thread.
int32_t MFSpeakText(const char *utf8, int32_t speed, int32_t language);
void MFStop(void);

#ifdef __cplusplus
}
#endif
#endif
