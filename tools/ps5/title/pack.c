/* The console makes some ten files a second, and the game has 24,000 small ones. So what the launcher
 * prepares (crates/horizon-client/src/console_launcher/game_files.rs) is two files, in the layout of
 * crates/horizon-core/src/prepared_files.rs: horizon-data.bin, which the game reads by itself, and
 * horizon-sounds.bin. Mods, and whatever else reads the folders themselves, find the same files here: the calls
 * of libc.c come when a name isn't there. Files copied one by one are used as they are: without
 * horizon-sounds.bin nothing here has a file. */
#include "pack.h"

#include <dirent.h>
#include <errno.h>
#include <fcntl.h>
#include <limits.h>
#include <pthread.h>
#include <stdatomic.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

#ifndef PACK_ROOT
#define PACK_ROOT "/data/horizon/resources"
#endif

int __real_open(const char *path, int flags, ...);
int __real_close(int file);
int __real_fstat(int file, struct stat *status);
ssize_t __real_pread(int file, void *buffer, size_t size, off_t at);

enum { PACKS = 2, HEADER = 40, FILES = 4096 };
#define VERSION 2

struct entry {
    uint32_t name, name_length;
    uint64_t data, length;
};

struct pack {
    const char *path;
    struct entry *entries;
    const char *names;
    uint32_t count;
    time_t made;
};

static struct pack packs[PACKS] = {
    {.path = PACK_ROOT "/horizon-sounds.bin"},
    {.path = PACK_ROOT "/horizon-data.bin"},
};
/* 0 until looked for, then 1, or -1 without them. Once loaded they stay: a reader may be in them. */
static atomic_int state;
static pthread_mutex_t lock = PTHREAD_MUTEX_INITIALIZER;

static uint64_t padded(uint64_t length) { return (length + 7) & ~7ull; }

static int read_whole(int file, void *buffer, size_t size, off_t at)
{
    while (size) {
        ssize_t read = __real_pread(file, buffer, size, at);
        if (read <= 0)
            return 0;
        buffer = (char *)buffer + read;
        size -= (size_t)read;
        at += read;
    }
    return 1;
}

static int load(struct pack *pack)
{
    unsigned char header[HEADER];
    uint32_t version, count;
    uint64_t root, source, pool;
    struct stat status;
    char *index = NULL;
    int file = __real_open(pack->path, O_RDONLY | O_CLOEXEC, 0);
    if (file < 0)
        return 0;
    if (__real_fstat(file, &status) != 0 || !read_whole(file, header, sizeof header, 0) || memcmp(header, "HZDATA\0\0", 8) != 0)
        goto bad;
    memcpy(&version, header + 8, 4);
    memcpy(&count, header + 12, 4);
    memcpy(&root, header + 16, 8);
    memcpy(&source, header + 24, 8);
    memcpy(&pool, header + 32, 8);
    uint64_t size = (uint64_t)status.st_size;
    if (version != VERSION || root > size || source > size || pool > size || count > size / sizeof(struct entry))
        goto bad;
    uint64_t start = HEADER + padded(root) + padded(source), entries = count * sizeof(struct entry);
    if (start + entries + pool > size || !(index = malloc(entries + pool + 1)) ||
        !read_whole(file, index, entries + pool, (off_t)start))
        goto bad;
    struct entry *all = (struct entry *)index;
    for (uint32_t i = 0; i < count; i++)
        if ((uint64_t)all[i].name + all[i].name_length > pool || all[i].data > size || all[i].length > size - all[i].data)
            goto bad;
    pack->entries = all;
    pack->names = index + entries;
    pack->count = count;
    pack->made = status.st_mtime;
    __real_close(file);
    return 1;
bad:
    fprintf(stderr, "%s: not a pack\n", pack->path);
    free(index);
    __real_close(file);
    return 0;
}

static int loaded(void)
{
    int known = atomic_load_explicit(&state, memory_order_acquire);
    if (known)
        return known > 0;
    pthread_mutex_lock(&lock);
    if (!(known = atomic_load(&state))) {
        known = load(&packs[0]) && load(&packs[1]) ? 1 : -1;
        if (known > 0)
            fprintf(stderr, "Game files in packs: %u and %u\n", packs[1].count, packs[0].count);
        atomic_store_explicit(&state, known, memory_order_release);
    }
    pthread_mutex_unlock(&lock);
    return known > 0;
}

void pack_replaced(const char *path)
{
    int absent = -1;
    if (path && strncmp(path, PACK_ROOT, sizeof PACK_ROOT - 1) == 0)
        atomic_compare_exchange_strong(&state, &absent, 0);
}

/* The name in the packs; NULL when `path` can't have one. */
static const char *inside(const char *path)
{
    static const char *const folders[] = {"assets", "data", "worldgen/structure"};
    if (!path || strncmp(path, PACK_ROOT "/", sizeof PACK_ROOT) != 0)
        return NULL;
    const char *name = path + sizeof PACK_ROOT;
    for (size_t i = 0; i < sizeof folders / sizeof *folders; i++) {
        size_t length = strlen(folders[i]);
        if (strncmp(name, folders[i], length) == 0 && (name[length] == '/' || !name[length]))
            return loaded() ? name : NULL;
    }
    return NULL;
}

static int compare(const struct pack *pack, uint32_t i, const char *name, size_t length)
{
    const struct entry *entry = &pack->entries[i];
    size_t shorter = entry->name_length < length ? entry->name_length : length;
    int order = memcmp(pack->names + entry->name, name, shorter);
    return order ? order : (entry->name_length > length) - (entry->name_length < length);
}

/* The first entry not before `name`. */
static uint32_t lower(const struct pack *pack, const char *name, size_t length)
{
    uint32_t from = 0, to = pack->count;
    while (from < to) {
        uint32_t middle = from + (to - from) / 2;
        if (compare(pack, middle, name, length) < 0)
            from = middle + 1;
        else
            to = middle;
    }
    return from;
}

static const struct entry *find(const char *name, const struct pack **in)
{
    size_t length = strlen(name);
    for (int i = 0; i < PACKS; i++) {
        uint32_t at = lower(&packs[i], name, length);
        if (at < packs[i].count && compare(&packs[i], at, name, length) == 0) {
            *in = &packs[i];
            return &packs[i].entries[at];
        }
    }
    return NULL;
}

/* `name` with the slash of a folder; its length, or 0 when it is too long. */
static size_t as_folder(const char *name, char folder[PATH_MAX])
{
    int length = snprintf(folder, PATH_MAX, "%s/", name);
    while (length > 1 && length < PATH_MAX && folder[length - 2] == '/')
        folder[--length] = 0;
    return length < PATH_MAX ? (size_t)length : 0;
}

static int starts(const struct pack *pack, uint32_t at, const char *folder, size_t length)
{
    return at < pack->count && pack->entries[at].name_length > length &&
           memcmp(pack->names + pack->entries[at].name, folder, length) == 0;
}

static int is_folder(const char *name)
{
    char folder[PATH_MAX];
    size_t length = as_folder(name, folder);
    for (int i = 0; length && i < PACKS; i++)
        if (starts(&packs[i], lower(&packs[i], folder, length), folder, length))
            return 1;
    return 0;
}

static void describe_file(const struct pack *pack, const struct entry *entry, struct stat *status)
{
    memset(status, 0, sizeof *status);
    status->st_mode = S_IFREG | 0444;
    status->st_nlink = 1;
    status->st_ino = (ino_t)(entry - pack->entries) * PACKS + (ino_t)(pack - packs) + 1;
    status->st_size = (off_t)entry->length;
    status->st_blksize = 16384;
    status->st_blocks = (entry->length + 511) / 512;
    status->st_mtime = status->st_ctime = status->st_atime = pack->made;
}

/* Each folder has a number of its own: walks tell by it whether they were there already. */
static void describe_folder(const char *name, size_t length, struct stat *status)
{
    uint32_t number = 2166136261u;
    for (size_t i = 0; i < length; i++)
        number = (number ^ (unsigned char)name[i]) * 16777619u;
    memset(status, 0, sizeof *status);
    status->st_mode = S_IFDIR | 0555;
    status->st_nlink = 2;
    status->st_ino = number | 0x80000000u;
    status->st_mtime = status->st_ctime = status->st_atime = packs[0].made;
}

int pack_stat(const char *path, struct stat *status)
{
    const char *name = inside(path);
    const struct pack *pack;
    const struct entry *entry = name ? find(name, &pack) : NULL;
    if (entry) {
        describe_file(pack, entry, status);
        return 0;
    }
    if (name && is_folder(name)) {
        size_t length = strlen(name);
        while (length && name[length - 1] == '/')
            length--;
        describe_folder(name, length, status);
        return 0;
    }
    errno = ENOENT;
    return -1;
}

/* The open ones, by descriptor: a file and how far it was read, or a folder and where its list is. */
enum { NOT_OURS, IS_FILE, IS_FOLDER };
static struct opened {
    atomic_int kind;
    const struct entry *entry;
    const struct pack *pack;
    _Atomic off_t at;
    char *folder;
    size_t length;
    uint32_t next[PACKS];
} opened[FILES];

static int kind(int file)
{
    return file >= 0 && file < FILES ? atomic_load_explicit(&opened[file].kind, memory_order_acquire) : NOT_OURS;
}

int pack_is(int file) { return kind(file) != NOT_OURS; }

int pack_open(const char *path, int flags)
{
    const char *name = inside(path);
    int folder = flags & O_DIRECTORY;
    if (!name || (flags & O_ACCMODE) != O_RDONLY || flags & (O_CREAT | O_TRUNC)) {
        errno = ENOENT;
        return -1;
    }
    const struct pack *pack = &packs[0];
    const struct entry *entry = folder ? NULL : find(name, &pack);
    if (folder ? !is_folder(name) : !entry) {
        errno = ENOENT;
        return -1;
    }
    char with_slash[PATH_MAX];
    size_t length = folder ? as_folder(name, with_slash) : 0;
    char *kept = folder ? strdup(with_slash) : NULL;
    if (folder && !kept) {
        errno = ENOMEM;
        return -1;
    }
    int file = __real_open(pack->path, O_RDONLY | (flags & O_CLOEXEC), 0);
    if (file < 0 || file >= FILES) {
        int error = file < 0 ? errno : EMFILE;
        if (file >= 0)
            __real_close(file);
        free(kept);
        errno = error;
        return -1;
    }
    struct opened *new = &opened[file];
    new->pack = pack;
    new->entry = entry;
    new->folder = kept;
    new->length = length;
    for (int p = 0; folder && p < PACKS; p++)
        new->next[p] = lower(&packs[p], kept, length);
    atomic_store(&new->at, 0);
    atomic_store_explicit(&new->kind, folder ? IS_FOLDER : IS_FILE, memory_order_release);
    return file;
}

void pack_close(int file)
{
    char *folder = opened[file].folder;
    opened[file].folder = NULL;
    atomic_store(&opened[file].kind, NOT_OURS);
    free(folder);
}

int pack_fstat(int file, struct stat *status)
{
    if (kind(file) == IS_FOLDER)
        describe_folder(opened[file].folder, opened[file].length - 1, status);
    else
        describe_file(opened[file].pack, opened[file].entry, status);
    return 0;
}

ssize_t pack_pread(int file, void *buffer, size_t size, off_t at)
{
    if (kind(file) == IS_FOLDER || at < 0) {
        errno = at < 0 ? EINVAL : EISDIR;
        return -1;
    }
    const struct entry *entry = opened[file].entry;
    if ((uint64_t)at >= entry->length)
        return 0;
    uint64_t left = entry->length - (uint64_t)at;
    return __real_pread(file, buffer, size < left ? size : left, (off_t)entry->data + at);
}

ssize_t pack_read(int file, const struct iovec *parts, int count)
{
    ssize_t all = 0;
    for (int i = 0; i < count; i++) {
        ssize_t read = pack_pread(file, parts[i].iov_base, parts[i].iov_len, atomic_load(&opened[file].at));
        if (read < 0)
            return all ? all : -1;
        atomic_fetch_add(&opened[file].at, read);
        all += read;
        if ((size_t)read < parts[i].iov_len)
            break;
    }
    return all;
}

off_t pack_lseek(int file, off_t offset, int from)
{
    if (kind(file) == IS_FOLDER) {
        if (offset != 0 || from != SEEK_SET) {
            errno = EINVAL;
            return -1;
        }
        for (int p = 0; p < PACKS; p++)
            opened[file].next[p] = lower(&packs[p], opened[file].folder, opened[file].length);
        return 0;
    }
    if (from == SEEK_CUR)
        offset += atomic_load(&opened[file].at);
    else if (from == SEEK_END)
        offset += (off_t)opened[file].entry->length;
    else if (from != SEEK_SET)
        offset = -1;
    if (offset < 0) {
        errno = EINVAL;
        return -1;
    }
    atomic_store(&opened[file].at, offset);
    return offset;
}

/* The folder's next name in one pack, its slash included if it is a folder; its length, 0 at the end. */
static size_t next_name(const struct opened *list, int p, const char **name)
{
    const struct pack *pack = &packs[p];
    if (!starts(pack, list->next[p], list->folder, list->length))
        return 0;
    const struct entry *entry = &pack->entries[list->next[p]];
    size_t rest = entry->name_length - list->length;
    *name = pack->names + entry->name + list->length;
    const char *slash = memchr(*name, '/', rest);
    return slash ? (size_t)(slash - *name) + 1 : rest;
}

int pack_getdents(int file, char *buffer, int size)
{
    struct opened *list = &opened[file];
    int used = 0;
    if (kind(file) != IS_FOLDER) {
        errno = ENOTDIR;
        return -1;
    }
    for (;;) {
        /* Both packs are in name order: the first of the two is next, once if both have it. */
        const char *next = NULL;
        size_t length = 0;
        for (int p = 0; p < PACKS; p++) {
            const char *name;
            size_t other = next_name(list, p, &name);
            if (!other)
                continue;
            int order = next ? memcmp(name, next, other < length ? other : length) : -1;
            if (order < 0 || (order == 0 && other < length)) {
                next = name;
                length = other;
            }
        }
        if (!next)
            return used;
        int folder = next[length - 1] == '/';
        size_t shown = length - (size_t)folder, record = (8 + shown + 1 + 3) & ~(size_t)3;
        if (shown <= 255) {
            if (used + (int)record > size)
                return used;
            char *at = buffer + used;
            uint32_t inode = 1;
            uint16_t record_length = (uint16_t)record;
            memset(at, 0, record);
            memcpy(at, &inode, 4);
            memcpy(at + 4, &record_length, 2);
            at[6] = folder ? DT_DIR : DT_REG;
            at[7] = (char)shown;
            memcpy(at + 8, next, shown);
            used += (int)record;
        }
        /* Past it, and past all in it: '0' comes right after '/'. */
        char past[PATH_MAX];
        if (list->length + length + 1 > sizeof past)
            return used;
        memcpy(past, list->folder, list->length);
        memcpy(past + list->length, next, length);
        size_t whole = list->length + length;
        if (folder)
            past[whole - 1] = '0';
        for (int p = 0; p < PACKS; p++) {
            uint32_t to = lower(&packs[p], past, whole);
            if (!folder && to < packs[p].count && compare(&packs[p], to, past, whole) == 0)
                to++;
            if (to > list->next[p])
                list->next[p] = to;
        }
    }
}
