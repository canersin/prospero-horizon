/* The game's 24,000 small files out of two large ones (pack.c). Paths are absolute. */
#pragma once
#include <sys/stat.h>
#include <sys/types.h>
#include <sys/uio.h>

/* As open and stat, for a name of the packs; ENOENT for any other. A folder opens with O_DIRECTORY. */
int pack_open(const char *path, int flags);
int pack_stat(const char *path, struct stat *status);
/* Whether the descriptor is one of those; the calls below are for them. */
int pack_is(int file);
/* Before the descriptor itself is closed. */
void pack_close(int file);
int pack_fstat(int file, struct stat *status);
ssize_t pack_read(int file, const struct iovec *parts, int count);
ssize_t pack_pread(int file, void *buffer, size_t size, off_t at);
off_t pack_lseek(int file, off_t offset, int from);
/* The console's records: a 32-bit inode, a 16-bit record length, an 8-bit type and name length, the name. */
int pack_getdents(int file, char *buffer, int size);
/* Something took this name: there may be packs now. */
void pack_replaced(const char *path);
