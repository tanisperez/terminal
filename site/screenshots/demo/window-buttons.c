// Preloaded into the headless sway: it only announces fullscreen, so the app would hide its
// minimize and maximize buttons. This announces every capability, as KDE and GNOME do.
#define _GNU_SOURCE
#include <dlfcn.h>
#include <stdint.h>

uint32_t wlr_xdg_toplevel_set_wm_capabilities(void *toplevel, uint32_t capabilities) {
    uint32_t (*set)(void *, uint32_t) = dlsym(RTLD_NEXT, "wlr_xdg_toplevel_set_wm_capabilities");
    (void)capabilities;
    return set(toplevel, 0xf);
}
