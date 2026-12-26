/*
 * Thread stacks out of the title's heap (docs/ps5.md).
 *
 * The console takes the stack of a thread from flexible memory, at most 1 GiB for the whole title and
 * all of it committed, and the game's threads ask for more together. The heap is in direct memory, about
 * 12 GiB. The payload SDK's own pthread_create, which this one calls, already does the same for threads
 * that ask for less than 2 MiB (link.py renames it).
 */
#include <errno.h>
#include <pthread.h>
#include <stdatomic.h>
#include <stdint.h>
#include <stdlib.h>

#define PAGE ((size_t)16 * 1024)
#define SMALLEST ((size_t)2 * 1024 * 1024)
#define READ_WRITE 3

int sceKernelMprotect(const void *address, size_t length, int protection);

int platform_pthread_create(pthread_t *thread, const pthread_attr_t *attributes, void *(*start)(void *),
                            void *argument);
int platform_pthread_join(pthread_t thread, void **value);
int platform_pthread_detach(pthread_t thread);

struct record {
    struct record *next;
    pthread_t thread;
    char *stack; /* its guard page first */
    void *(*start)(void *);
    void *argument;
    int detached;
    atomic_int finished;
};

static pthread_mutex_t lock = PTHREAD_MUTEX_INITIALIZER;
static struct record *records;

static void *run(void *opaque)
{
    struct record *record = opaque;
    void *result = record->start(record->argument);
    atomic_store(&record->finished, 1);
    return result;
}

static void release(struct record *record)
{
    sceKernelMprotect(record->stack, PAGE, READ_WRITE);
    free(record->stack);
    free(record);
}

/* A detached thread can't free the stack it runs on. It stays joinable underneath, and the next thread to
 * start joins the ones that have ended. */
static void reap(void)
{
    struct record *ended = NULL;
    pthread_mutex_lock(&lock);
    for (struct record **at = &records; *at;) {
        struct record *record = *at;
        if (record->detached && atomic_load(&record->finished)) {
            *at = record->next;
            record->next = ended;
            ended = record;
        } else {
            at = &record->next;
        }
    }
    pthread_mutex_unlock(&lock);
    while (ended) {
        struct record *next = ended->next;
        platform_pthread_join(ended->thread, NULL);
        release(ended);
        ended = next;
    }
}

int __wrap_pthread_create(pthread_t *thread, const pthread_attr_t *attributes, void *(*start)(void *),
                          void *argument)
{
    reap();
    void *placed = NULL;
    size_t size = 0;
    if (!attributes || pthread_attr_getstacksize(attributes, &size) != 0 || size < SMALLEST ||
        pthread_attr_getstackaddr(attributes, &placed) != 0 || placed)
        return platform_pthread_create(thread, attributes, start, argument);

    size = (size + PAGE - 1) & ~(PAGE - 1);
    struct record *record = calloc(1, sizeof *record);
    pthread_attr_t own;
    if (!record || pthread_attr_init(&own) != 0) {
        free(record);
        return EAGAIN;
    }
    int state = PTHREAD_CREATE_JOINABLE;
    pthread_attr_getdetachstate(attributes, &state);
    record->detached = state == PTHREAD_CREATE_DETACHED;
    record->start = start;
    record->argument = argument;
    int result = EAGAIN;
    if (posix_memalign((void **)&record->stack, PAGE, PAGE + size) == 0) {
        sceKernelMprotect(record->stack, PAGE, 0);
        result = pthread_attr_setstack(&own, record->stack + PAGE, size);
        if (result == 0)
            result = platform_pthread_create(&record->thread, &own, run, record);
        if (result != 0)
            release(record);
    } else {
        free(record);
    }
    pthread_attr_destroy(&own);
    if (result != 0)
        return result;
    *thread = record->thread;
    pthread_mutex_lock(&lock);
    record->next = records;
    records = record;
    pthread_mutex_unlock(&lock);
    return 0;
}

int __wrap_pthread_join(pthread_t thread, void **value)
{
    int result = platform_pthread_join(thread, value);
    if (result != 0)
        return result;
    struct record *found = NULL;
    pthread_mutex_lock(&lock);
    for (struct record **at = &records; *at; at = &(*at)->next) {
        if (pthread_equal((*at)->thread, thread)) {
            found = *at;
            *at = found->next;
            break;
        }
    }
    pthread_mutex_unlock(&lock);
    if (found)
        release(found);
    return 0;
}

int __wrap_pthread_detach(pthread_t thread)
{
    pthread_mutex_lock(&lock);
    for (struct record *record = records; record; record = record->next) {
        if (pthread_equal(record->thread, thread)) {
            int result = record->detached ? EINVAL : 0;
            record->detached = 1;
            pthread_mutex_unlock(&lock);
            return result;
        }
    }
    pthread_mutex_unlock(&lock);
    return platform_pthread_detach(thread);
}
