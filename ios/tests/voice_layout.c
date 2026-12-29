/* Exercise the full app with the same phone double as the conversation suite. */
#define UINativeApp_Next phone_next
#include "fake_phone.c"
#undef UINativeApp_Next
#include <assert.h>

int UINativeApp_Next(int ms) {
    static int voice, checked;
    if (voice) {
        const View *v = &views[0];
        const UINativeControl *mic = &v->tree[find(getenv("LUNA_ENGLISH") ? "Stop listening" : "Parar de ouvir")];
        assert(mic->height >= 44 && mic->y + mic->height <= height);
        int lists = 0;
        for (int i = 0; i < v->controls; ++i) {
            const UINativeControl *c = &v->tree[i];
            if (c->kind != UI_NATIVE_SCROLL) continue;
            assert(c->height >= 28 && c->y + c->height <= mic->y);
            assert(c->x >= 0 && c->x + c->width <= width);
            ++lists;
        }
        assert(lists == 1);
        assert(ms == (height < 240 ? -1 : 90));
    }
    int result = phone_next(ms);
    if (result >= 0) voice = 1;
    if (result == -2) ++checked;
    if (result == -3) assert(voice && checked == 10);
    return result;
}
