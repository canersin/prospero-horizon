/*
 * The console's modules a title has to ask for: the keyboard's, the mouse's and USB's (docs/ps5.md). link.py
 * names their functions as imports, which the console may leave null until the module is loaded; what stays
 * null is looked up in the module.
 */
#include <pthread.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>

int sceKernelGetModuleList(int *handles, size_t capacity, size_t *count);
int sceKernelGetModuleInfo(int handle, void *info);
int sceKernelDlsym(int handle, const char *name, void **address);

void each_import(void (*visit)(const char *name, const void *address));

static pthread_mutex_t one_at_a_time = PTHREAD_MUTEX_INITIALIZER;
static const char *wanted;
static const void *found;

static void compare(const char *name, const void *address)
{
    if (strcmp(name, wanted) == 0)
        found = address;
}

static const void *imported(const char *name)
{
    wanted = name;
    found = NULL;
    each_import(compare);
    return found;
}

static int loaded_module(const char *name)
{
    static int handles[512];
    size_t count = 0;
    if (sceKernelGetModuleList(handles, 512, &count) != 0)
        return -1;
    /* The size of the console's structure, which it checks, differs between system versions. */
    static const uint64_t sizes[] = {0x160, 0x1a8, 0x1b0, 0x158, 0x200};
    for (size_t i = 0; i < count && i < 512; i++) {
        for (size_t s = 0; s < sizeof sizes / sizeof *sizes; s++) {
            struct {
                uint64_t size;
                char name[256];
                uint8_t rest[1024];
            } info = {.size = sizes[s]};
            if (sceKernelGetModuleInfo(handles[i], &info) != 0)
                continue;
            info.name[sizeof info.name - 1] = 0;
            if (strstr(info.name, name))
                return handles[i];
            break;
        }
    }
    return -1;
}

/* Loads module `id` and fills in `functions` by `names`. Whether every one is there. */
int title_module(uint16_t id, const char *module, const char *const *names, const void **functions, int count)
{
    pthread_mutex_lock(&one_at_a_time);
    int (*load)(uint16_t) = (int (*)(uint16_t))(uintptr_t)imported("sceSysmoduleLoadModule");
    int loaded = load ? load(id) : -1;
    int handle = -2, missing = 0, looked_up = 0;
    for (int i = 0; i < count; i++) {
        functions[i] = imported(names[i]);
        if (!functions[i]) {
            void *address = NULL;
            if (handle == -2)
                handle = loaded_module(module);
            if (handle >= 0 && sceKernelDlsym(handle, names[i], &address) == 0)
                functions[i] = address;
            looked_up += functions[i] != NULL;
        }
        missing += functions[i] == NULL;
    }
    fprintf(stderr, "Module %s: load %#x, %d of %d functions (%d looked up)\n", module, (unsigned)loaded,
            count - missing, count, looked_up);
    pthread_mutex_unlock(&one_at_a_time);
    return missing == 0;
}
