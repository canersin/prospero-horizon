/* The libc functions Rust's std and crates name that the console lacks (docs/ps5.md). */
/* First: sys/event.h needs its types. */
#include <sys/types.h>

#include <dirent.h>
#include <errno.h>
#include <fcntl.h>
#include <immintrin.h>
#include <limits.h>
#include <poll.h>
#include <pthread.h>
#include <pthread_np.h>
#include <signal.h>
#include <stdarg.h>
#include <stdatomic.h>
#include <stddef.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/event.h>
#include <sys/file.h>
#include <sys/stat.h>
#include <sys/sysctl.h>
#include <sys/time.h>
#include <sys/uio.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

#include "links.h"
#include "pack.h"

static int kernel_random(const char *source, void *buffer, size_t size)
{
    size_t got = size;
    return sysctlbyname(source, buffer, &got, NULL, 0) == 0 && got == size;
}

__attribute__((target("rdrnd"))) static int processor_random(void *buffer, size_t size)
{
    for (size_t done = 0; done < size;) {
        unsigned long long value = 0;
        int tries = 0;
        /* Some AMD processors report success with all bits set when their generator has stopped. */
        while (!_rdrand64_step(&value) || value == ~0ull)
            if (++tries == 100)
                return 0;
        size_t part = size - done < sizeof value ? size - done : sizeof value;
        memcpy((uint8_t *)buffer + done, &value, part);
        done += part;
    }
    return 1;
}

/* Keys and tokens are made from this, so it is the kernel's generator, the processor's or an error: never
 * arc4random, which the title's platform layer seeds from the clock. libSceRandom isn't loaded in a title. */
ssize_t getrandom(void *buffer, size_t size, unsigned flags)
{
    (void)flags;
    for (size_t done = 0; done < size;) {
        uint8_t *at = (uint8_t *)buffer + done;
        size_t part = size - done < 64 ? size - done : 64; /* the kernel's largest answer */
        if (!kernel_random("kern.rng_pseudo", at, part) && !kernel_random("kern.arandom", at, part) &&
            !processor_random(at, part)) {
            errno = EIO;
            return -1;
        }
        done += part;
    }
    return (ssize_t)size;
}

int __real_sysctl(const int *name, u_int length, void *old, size_t *old_size, const void *new,
                  size_t new_size);

/* std finds the executable this way, and the console doesn't tell a title. */
int __wrap_sysctl(const int *name, u_int length, void *old, size_t *old_size, const void *new,
                  size_t new_size)
{
    static const char path[] = "/app0/eboot.bin";
    if (length == 4 && name[0] == CTL_KERN && name[1] == KERN_PROC &&
        name[2] == KERN_PROC_PATHNAME && old_size) {
        size_t room = *old_size;
        *old_size = sizeof path;
        if (!old)
            return 0;
        if (room < sizeof path) {
            errno = ENOMEM;
            return -1;
        }
        memcpy(old, path, sizeof path);
        return 0;
    }
    return __real_sysctl(name, length, old, old_size, new, new_size);
}

/* The FreeBSD 11 versions link.py binds std's names to. */
int ps5_abi_stat(const char *path, struct stat *status) { return stat(path, status); }
int ps5_abi_lstat(const char *path, struct stat *status) { return lstat(path, status); }
int ps5_abi_fstat(int file, struct stat *status) { return fstat(file, status); }
int ps5_abi_fstatat(int directory, const char *path, struct stat *status, int flags)
{
    return fstatat(directory, path, status, flags);
}
struct dirent *ps5_abi_readdir(DIR *directory)
{
    struct dirent *entry = readdir(directory);
    if (entry && links_name(entry->d_name)) {
        entry->d_type = DT_LNK;
        entry->d_namlen = strlen(entry->d_name);
    }
    return entry;
}

/* One change to an event queue; 0 or its error. Triggering a user event together with EV_ADD, as the mio
 * crate does to wake a thread, wakes nobody on the console; triggering the one that is there does. */
static int change_event(int queue, struct kevent change)
{
    unsigned short flags = change.flags;
    change.flags &= ~EV_RECEIPT;
    int triggers = change.filter == EVFILT_USER && change.fflags & NOTE_TRIGGER && flags & EV_ADD;
    if (triggers)
        change.flags = 0;
    int result = kevent(queue, &change, 1, NULL, 0, NULL);
    if (result < 0 && errno == ENOENT && triggers) {
        change.flags = flags & ~EV_RECEIPT;
        result = kevent(queue, &change, 1, NULL, 0, NULL);
    }
    if (result >= 0)
        return 0;
    int error = errno;
    static atomic_int lines;
    if (error != ENOENT && atomic_fetch_add(&lines, 1) < 20)
        fprintf(stderr, "PS5 refused kevent: filter %d, flags %#x, fflags %#x: %s\n", change.filter,
                change.flags, change.fflags, strerror(error));
    return error;
}

/* The console refuses EV_RECEIPT, which asks for each change's own result in `events`: the changes are made
 * one by one and answered here. `events` can be `changes`. */
int ps5_abi_kevent(int queue, const struct kevent *changes, int change_count,
                   struct kevent *events, int event_count, const struct timespec *timeout)
{
    int answered = 0;
    for (int i = 0; i < change_count; i++) {
        struct kevent change = changes[i];
        int error = change_event(queue, change);
        if (!(change.flags & EV_RECEIPT) && !error)
            continue;
        if (answered == event_count) {
            if (!error)
                continue;
            errno = error;
            return -1;
        }
        change.flags = EV_ERROR;
        change.data = error;
        events[answered++] = change;
    }
    if (answered || event_count == 0)
        return answered;
    return kevent(queue, NULL, 0, events, event_count, timeout);
}

/* A title has no working folder: the console refuses chdir, and doesn't say which one it is in. The game's
 * is kept here instead. Every file call of the title and of the platform layer ends in one of the wrapped
 * ones below (link.py), which make a relative path absolute. start.c sets the first folder. */
static pthread_mutex_t folder_lock = PTHREAD_MUTEX_INITIALIZER;
static char folder[PATH_MAX] = "/";

/* `path`, or `whole` with it in the game's folder; NULL and errno where that is too long. */
static const char *absolute(const char *path, char whole[PATH_MAX])
{
    if (!path || path[0] == '/' || path[0] == 0)
        return path;
    pthread_mutex_lock(&folder_lock);
    int length = snprintf(whole, PATH_MAX, "%s/%s", folder, path);
    pthread_mutex_unlock(&folder_lock);
    if (length >= PATH_MAX) {
        errno = ENAMETOOLONG;
        return NULL;
    }
    return whole;
}

int __wrap_chdir(const char *path)
{
    char whole[PATH_MAX], resolved[PATH_MAX];
    struct stat status;
    if (!(path = absolute(path, whole)) || !realpath(path, resolved) || stat(resolved, &status) != 0)
        return -1;
    if (!S_ISDIR(status.st_mode)) {
        errno = ENOTDIR;
        return -1;
    }
    pthread_mutex_lock(&folder_lock);
    strcpy(folder, resolved);
    pthread_mutex_unlock(&folder_lock);
    return 0;
}

#define WITH_ABSOLUTE(path, failed)                                                                      \
    char whole[PATH_MAX];                                                                                \
    if (path && !(path = absolute(path, whole)))                                                         \
    return failed

/* `result`, with a line in the log where the console refused the call: the game's own errors don't say
 * which one it was. */
static int checked(int result, const char *call, const char *path, int file)
{
    static atomic_int lines;
    if (result < 0 && errno == EPERM && atomic_fetch_add(&lines, 1) < 50) {
        fprintf(stderr, "PS5 refused %s: %s (file %d)\n", call, path ? path : "", file);
        errno = EPERM;
    }
    return result;
}

int __real_open(const char *path, int flags, ...);
/* `path` itself, or out of the packs (pack.c). A folder of theirs can be there, empty: theirs is the one. */
static int open_one(const char *path, int flags, int mode)
{
    int file = flags & O_DIRECTORY ? pack_open(path, flags) : -1;
    if (file < 0)
        file = __real_open(path, flags, mode);
    return file < 0 && errno == ENOENT ? pack_open(path, flags) : file;
}

int __wrap_open(const char *path, int flags, ...)
{
    int mode = 0;
    if (flags & O_CREAT) {
        va_list arguments;
        va_start(arguments, flags);
        mode = va_arg(arguments, int);
        va_end(arguments);
    }
    WITH_ABSOLUTE(path, -1);
    int file = open_one(path, flags, mode);
    if (file < 0 && errno == ENOENT) {
        char led[PATH_MAX];
        const char *target = links_follow(path, led, !(flags & O_NOFOLLOW));
        if (target)
            file = open_one(target, flags, mode);
        else if (flags & O_NOFOLLOW && links_is_link(path))
            errno = ELOOP;
    }
    return checked(file, "open", path, -1);
}

FILE *__real_fopen(const char *path, const char *mode);
FILE *__wrap_fopen(const char *path, const char *mode)
{
    WITH_ABSOLUTE(path, NULL);
    FILE *file = __real_fopen(path, mode);
    char led[PATH_MAX];
    const char *target = file || errno != ENOENT ? NULL : links_follow(path, led, 1);
    return target ? __real_fopen(target, mode) : file;
}

int __real_stat(const char *path, struct stat *status);
static int stat_one(const char *path, struct stat *status)
{
    int result = __real_stat(path, status);
    return result < 0 && errno == ENOENT ? pack_stat(path, status) : result;
}

int __wrap_stat(const char *path, struct stat *status)
{
    WITH_ABSOLUTE(path, -1);
    int result = stat_one(path, status);
    char led[PATH_MAX];
    const char *target = result == 0 || errno != ENOENT ? NULL : links_follow(path, led, 1);
    return target ? stat_one(target, status) : result;
}

/* The console refuses lstat, so a file is described through a descriptor that no link was followed to. Of
 * a link only that it is one can be told. */
int __real_lstat(const char *path, struct stat *status);
static int describe_link(struct stat *status)
{
    memset(status, 0, sizeof *status);
    status->st_mode = S_IFLNK | 0777;
    status->st_nlink = 1;
    return 0;
}

static int describe(const char *path, struct stat *status)
{
    int result = __real_lstat(path, status);
    if (result < 0 && errno == ENOENT)
        return pack_stat(path, status);
    if (result == 0 || errno != EPERM)
        return result;
    int file = __real_open(path, O_RDONLY | O_NOFOLLOW | O_NONBLOCK | O_CLOEXEC, 0);
    if (file >= 0) {
        result = fstat(file, status);
        int error = errno;
        close(file);
        errno = error;
        return result;
    }
    if (errno == ELOOP || errno == EMLINK)
        return describe_link(status);
    if (errno == ENOENT)
        return pack_stat(path, status);
    if (errno == ENOTDIR)
        return -1;
    /* It can't be opened, a socket say. */
    return checked(__real_stat(path, status), "lstat", path, -1);
}

int __wrap_lstat(const char *path, struct stat *status)
{
    WITH_ABSOLUTE(path, -1);
    int result = describe(path, status);
    if (result == 0 || errno != ENOENT)
        return result;
    if (links_is_link(path))
        return describe_link(status);
    char led[PATH_MAX];
    const char *target = links_follow(path, led, 0);
    return target ? describe(target, status) : result;
}

int title_symlink(const char *target, const char *path)
{
    WITH_ABSOLUTE(path, -1);
    return checked(links_make(target, path), "symlink", path, -1);
}

int __real_mkdir(const char *path, mode_t mode);
int __wrap_mkdir(const char *path, mode_t mode)
{
    WITH_ABSOLUTE(path, -1);
    return checked(__real_mkdir(path, mode), "mkdir", path, -1);
}

int __real_rmdir(const char *path);
int __wrap_rmdir(const char *path)
{
    WITH_ABSOLUTE(path, -1);
    return checked(__real_rmdir(path), "rmdir", path, -1);
}

int __real_unlink(const char *path);
int __wrap_unlink(const char *path)
{
    WITH_ABSOLUTE(path, -1);
    int result = __real_unlink(path);
    if (result < 0 && errno == ENOENT)
        result = links_remove(path);
    return checked(result, "unlink", path, -1);
}

int __real_chmod(const char *path, mode_t mode);
int __wrap_chmod(const char *path, mode_t mode)
{
    WITH_ABSOLUTE(path, -1);
    return checked(__real_chmod(path, mode), "chmod", path, -1);
}

int __real_utimes(const char *path, const struct timeval *times);
int __wrap_utimes(const char *path, const struct timeval *times)
{
    WITH_ABSOLUTE(path, -1);
    return checked(__real_utimes(path, times), "utimes", path, -1);
}

int __real_rename(const char *from, const char *to);
int __wrap_rename(const char *from, const char *to)
{
    char other[PATH_MAX];
    if (to && !(to = absolute(to, other)))
        return -1;
    WITH_ABSOLUTE(from, -1);
    int result = __real_rename(from, to);
    if (result == 0 && links_is_link(to))
        links_remove(to); /* what took its name replaces it */
    if (result == 0)
        pack_replaced(to);
    return checked(result, "rename", to, -1);
}

/* The console copies no event queue's, file's or socket's descriptor: fcntl answers EINVAL. Its copy is the same
 * number then, and it closes with the last of them. Copies share a file's place and locks, and a socket's options,
 * anyway. */
#define COPIED 4096
static atomic_int copies[COPIED];

int __real_close(int file);
int __wrap_close(int file)
{
    if (file >= 0 && file < COPIED) {
        int left = atomic_load(&copies[file]);
        while (left > 0)
            if (atomic_compare_exchange_weak(&copies[file], &left, left - 1))
                return 0;
    }
    if (pack_is(file))
        pack_close(file);
    return __real_close(file);
}

ssize_t __real_readv(int file, const struct iovec *parts, int count);
ssize_t __wrap_readv(int file, const struct iovec *parts, int count)
{
    return pack_is(file) ? pack_read(file, parts, count) : __real_readv(file, parts, count);
}
ssize_t __real_read(int file, void *buffer, size_t size);
ssize_t __wrap_read(int file, void *buffer, size_t size)
{
    struct iovec whole = {buffer, size};
    return pack_is(file) ? pack_read(file, &whole, 1) : __real_read(file, buffer, size);
}
ssize_t __real_pread(int file, void *buffer, size_t size, off_t at);
ssize_t __wrap_pread(int file, void *buffer, size_t size, off_t at)
{
    return pack_is(file) ? pack_pread(file, buffer, size, at) : __real_pread(file, buffer, size, at);
}
off_t __real_lseek(int file, off_t offset, int from);
off_t __wrap_lseek(int file, off_t offset, int from)
{
    return pack_is(file) ? pack_lseek(file, offset, from) : __real_lseek(file, offset, from);
}
int __real_fstat(int file, struct stat *status);
int __wrap_fstat(int file, struct stat *status)
{
    return pack_is(file) ? pack_fstat(file, status) : __real_fstat(file, status);
}
int __real_getdents(int file, char *buffer, int size);
int __wrap_getdents(int file, char *buffer, int size)
{
    return pack_is(file) ? pack_getdents(file, buffer, size) : __real_getdents(file, buffer, size);
}

int __real_fcntl(int file, int command, ...);
int __wrap_fcntl(int file, int command, ...)
{
    va_list arguments;
    va_start(arguments, command);
    void *argument = va_arg(arguments, void *);
    va_end(arguments);
    int result = __real_fcntl(file, command, argument);
    if (result >= 0 || errno == EBADF)
        return result;
    /* A title starts no other program, so a descriptor that can't be marked for closing then is as good. */
    if (command == F_SETFD)
        return 0;
    int error = errno;
    struct stat status = {0};
    if (error == EINVAL && (command == F_DUPFD || command == F_DUPFD_CLOEXEC)
        && file < COPIED && (intptr_t)argument <= file
        && (fstat(file, &status) != 0 || S_ISFIFO(status.st_mode) || S_ISREG(status.st_mode)
            || S_ISSOCK(status.st_mode) || (status.st_mode & S_IFMT) == 0)) {
        atomic_fetch_add(&copies[file], 1);
        return file;
    }
    fprintf(stderr, "PS5 refused fcntl %d on file %d (mode %#o): %s\n", command, file,
            (unsigned)status.st_mode, strerror(error));
    errno = error;
    return -1;
}

int __real_fchmod(int file, mode_t mode);
int __wrap_fchmod(int file, mode_t mode) { return checked(__real_fchmod(file, mode), "fchmod", NULL, file); }
int __real_ftruncate(int file, off_t size);
int __wrap_ftruncate(int file, off_t size)
{
    return checked(__real_ftruncate(file, size), "ftruncate", NULL, file);
}
int __real_flock(int file, int operation);
int __wrap_flock(int file, int operation)
{
    return checked(__real_flock(file, operation), "flock", NULL, file);
}
int __real_fsync(int file);
int __wrap_fsync(int file) { return checked(__real_fsync(file), "fsync", NULL, file); }
/* FreeBSD got it after the version the console's libc comes from, so it isn't relied on. */
int __wrap_fdatasync(int file) { return __wrap_fsync(file); }

char *getcwd(char *buffer, size_t size)
{
    if (buffer && size == 0) {
        errno = EINVAL;
        return NULL;
    }
    char *result = buffer;
    pthread_mutex_lock(&folder_lock);
    size_t needed = strlen(folder) + 1;
    if (!buffer) {
        result = malloc(size > needed ? size : needed);
    } else if (size < needed) {
        errno = ERANGE;
        result = NULL;
    }
    if (result)
        memcpy(result, folder, needed);
    pthread_mutex_unlock(&folder_lock);
    return result;
}

/* What the platform layer's realpath starts a relative path from. */
char *__wrap_ps5_getcwd(char *buffer, size_t size)
{
    return getcwd(buffer, size);
}

/* Calls newer than the console's libc, made from the ones it has. A title starts no other program,
 * so setting close-on-exec in a second step can't leak a descriptor. */
static int set_flags(int file, int close_on_exec, int nonblocking)
{
    if (close_on_exec && fcntl(file, F_SETFD, FD_CLOEXEC) < 0)
        return -1;
    int flags = fcntl(file, F_GETFL);
    if (flags < 0)
        return -1;
    int wanted = nonblocking ? flags | O_NONBLOCK : flags & ~O_NONBLOCK;
    return wanted == flags ? 0 : fcntl(file, F_SETFL, wanted);
}

static void close_keeping_errno(int file)
{
    int error = errno;
    close(file);
    errno = error;
}

int pipe2(int files[2], int flags)
{
    if (pipe(files) < 0)
        return -1;
    for (int i = 0; i < 2; i++) {
        if (set_flags(files[i], flags & O_CLOEXEC, flags & O_NONBLOCK) < 0) {
            close_keeping_errno(files[0]);
            close_keeping_errno(files[1]);
            return -1;
        }
    }
    return 0;
}

int ppoll(struct pollfd *files, nfds_t count, const struct timespec *timeout, const sigset_t *mask)
{
    if (mask) { /* poll can't swap the mask atomically */
        errno = ENOSYS;
        return -1;
    }
    int milliseconds = -1;
    if (timeout) {
        if (timeout->tv_sec < 0 || timeout->tv_nsec < 0 || timeout->tv_nsec >= 1000000000) {
            errno = EINVAL;
            return -1;
        }
        /* Rounded up, so a wait never ends early. */
        long part = (timeout->tv_nsec + 999999) / 1000000;
        milliseconds = timeout->tv_sec > (INT_MAX - part) / 1000
                           ? INT_MAX
                           : (int)(timeout->tv_sec * 1000 + part);
    }
    return poll(files, count, milliseconds);
}

/* The kernel refuses a title every access() call, so this can only tell whether the file is there. */
int faccessat(int directory, const char *path, int mode, int flags)
{
    (void)mode;
    struct stat status;
    return fstatat(directory, path, &status, flags & AT_SYMLINK_NOFOLLOW);
}

/* A title sees no symbolic links, so whatever exists isn't one. */
ssize_t readlinkat(int directory, const char *path, char *buffer, size_t size)
{
    (void)buffer, (void)size;
    struct stat status;
    if (fstatat(directory, path, &status, AT_SYMLINK_NOFOLLOW) == 0)
        errno = EINVAL;
    return -1;
}

/* FreeBSD 12's name for the console's call, which returns nothing. */
int pthread_setname_np(pthread_t thread, const char *name)
{
    pthread_set_name_np(thread, name);
    return 0;
}

/* What a title can't do at all. */
static int unsupported(void)
{
    errno = ENOSYS;
    return -1;
}
int chroot(const char *path)
{
    (void)path;
    return unsupported();
}
int linkat(int from_directory, const char *from, int to_directory, const char *to, int flags)
{
    (void)from_directory, (void)from, (void)to_directory, (void)to, (void)flags;
    return unsupported();
}
int setpgid(pid_t process, pid_t group)
{
    (void)process, (void)group;
    return unsupported();
}
int setgid(gid_t group)
{
    (void)group;
    return unsupported();
}
int waitid(idtype_t kind, id_t id, siginfo_t *info, int options)
{
    (void)kind, (void)id, (void)info, (void)options;
    return unsupported();
}
/* Backtraces look for loaded objects here; a panic then prints without frames. */
int dl_iterate_phdr(void *callback, void *data)
{
    (void)callback, (void)data;
    return 0;
}
