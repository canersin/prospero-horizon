/* Links a title makes for itself: links.c. Paths are absolute. */
#pragma once
#include <limits.h>

/* symlink. */
int links_make(const char *target, const char *path);
/* Where `path`, which isn't there, leads through a link; NULL if through none. `last_too`: its last name can be
 * the link. Keeps errno. */
const char *links_follow(const char *path, char out[PATH_MAX], int last_too);
/* Whether `path` itself is a link. Keeps errno. */
int links_is_link(const char *path);
/* unlink, of a link. */
int links_remove(const char *path);
/* Turns a link's file name in a folder's list into the link's name; 0 for any other name. */
int links_name(char *name);
