/* Symbolic links for a title, which can make none. The game mirrors its 25,000 prepared files into the folder of
 * each set of mods with a few hundred links. Here a link is a small file beside where it would be, NAME.ps5-link,
 * holding its target; the file calls in libc.c come here when a name isn't there. Only the folders under
 * mod-content have links, so no other missing file costs more than before. */
#include "links.h"
#include <errno.h>
#include <fcntl.h>
#include <limits.h>
#include <stdio.h>
#include <string.h>
#include <unistd.h>

#define SUFFIX ".ps5-link"

int __real_open(const char *path, int flags, ...);
int __real_unlink(const char *path);

/* The part of `path` that can have links, from its slash; NULL without one. */
static const char *linked_part(const char *path)
{
    static const char folder[] = "/mod-content/";
    const char *found = path ? strstr(path, folder) : NULL;
    return found ? found + sizeof folder - 2 : NULL;
}

/* The file that is the link at the first `length` bytes of `path`. */
static int link_file(char file[PATH_MAX], const char *path, size_t length)
{
    return snprintf(file, PATH_MAX, "%.*s" SUFFIX, (int)length, path) < PATH_MAX;
}

int links_make(const char *target, const char *path)
{
    char file[PATH_MAX];
    if (!linked_part(path) || target[0] != '/') {
        errno = EPERM;
        return -1;
    }
    if (!link_file(file, path, strlen(path))) {
        errno = ENAMETOOLONG;
        return -1;
    }
    int link = __real_open(file, O_WRONLY | O_CREAT | O_EXCL | O_CLOEXEC, 0666);
    if (link < 0)
        return -1;
    size_t length = strlen(target);
    ssize_t written = write(link, target, length);
    int error = written < 0 ? errno : ENOSPC;
    close(link);
    if (written == (ssize_t)length)
        return 0;
    __real_unlink(file);
    errno = error;
    return -1;
}

const char *links_follow(const char *path, char out[PATH_MAX], int last_too)
{
    int error = errno;
    const char *result = NULL;
    const char *at = linked_part(path);
    while (at && *at && !result) {
        const char *end = at + 1 + strcspn(at + 1, "/");
        if (!*end && !last_too)
            break;
        char file[PATH_MAX];
        int link = link_file(file, path, end - path) ? __real_open(file, O_RDONLY | O_CLOEXEC, 0) : -1;
        if (link >= 0) {
            ssize_t length = read(link, out, PATH_MAX - 1);
            close(link);
            if (length > 0 && length + strlen(end) < PATH_MAX) {
                strcpy(out + length, end);
                result = out;
            }
        }
        at = end;
    }
    errno = error;
    return result;
}

int links_is_link(const char *path)
{
    int error = errno;
    char file[PATH_MAX];
    int there = linked_part(path) && link_file(file, path, strlen(path)) ? __real_open(file, O_RDONLY | O_CLOEXEC, 0) : -1;
    if (there >= 0)
        close(there);
    errno = error;
    return there >= 0;
}

int links_remove(const char *path)
{
    char file[PATH_MAX];
    if (linked_part(path) && link_file(file, path, strlen(path)))
        return __real_unlink(file);
    errno = ENOENT;
    return -1;
}

int links_name(char *name)
{
    size_t length = strlen(name), suffix = sizeof SUFFIX - 1;
    if (length <= suffix || strcmp(name + length - suffix, SUFFIX) != 0)
        return 0;
    name[length - suffix] = 0;
    return 1;
}
