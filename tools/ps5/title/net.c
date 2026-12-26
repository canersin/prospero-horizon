/*
 * The network calls the console refuses to a title (docs/ps5.md).
 *
 * getaddrinfo: the question itself is asked in
 * crates/horizon-protocol/src/resolver/ps5.rs, of the name servers the console's network settings have.
 */
#include <sys/types.h>
#include <sys/ioctl.h>
#include <sys/socket.h>

#include <errno.h>
#include <fcntl.h>
#include <netdb.h>
#include <netinet/in.h>
#include <pthread.h>
#include <stdarg.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

enum { ADDRESSES = 8, INFO_PRIMARY_DNS = 17, INFO_SECONDARY_DNS = 18 };

int title_lookup(const char *name, uint8_t (*addresses)[4], int room, int numeric);
int title_module(uint16_t id, const char *module, const char *const *names, const void **functions, int count);
int sceKernelLoadStartModule(const char *path, size_t size, const void *arguments, uint32_t flags, void *option,
                             int *result);

/* The console's own way to a socket that doesn't wait. */
#ifndef SO_NBIO
#define SO_NBIO 0x1200
#endif

/* The console refuses every ioctl on a socket, and fcntl's F_SETFL (EACCES), and Rust's std makes a socket wait or not with one: before each
 * connection that has a time limit. */
int __real_ioctl(int file, unsigned long command, ...);
int __wrap_ioctl(int file, unsigned long command, ...)
{
    va_list arguments;
    va_start(arguments, command);
    void *argument = va_arg(arguments, void *);
    va_end(arguments);
    if (command != FIONBIO)
        return __real_ioctl(file, command, argument);
    int nonblocking = *(int *)argument != 0;
    if (setsockopt(file, SOL_SOCKET, SO_NBIO, &nonblocking, sizeof nonblocking) == 0)
        return 0;
    /* Not a socket. */
    int flags = fcntl(file, F_GETFL);
    return flags < 0 ? -1 : fcntl(file, F_SETFL, nonblocking ? flags | O_NONBLOCK : flags & ~O_NONBLOCK);
}

int __real_connect(int file, const struct sockaddr *address, socklen_t length);
int __wrap_connect(int file, const struct sockaddr *address, socklen_t length)
{
    int result = __real_connect(file, address, length);
    if (result != 0 && (errno == EACCES || errno == EPERM || errno == EINVAL)) {
        int error = errno;
        fprintf(stderr, "PS5 refused a connection (family %d): %s\n", address->sa_family, strerror(error));
        errno = error;
    }
    return result;
}

static const void *network[2];

static void find_network(void)
{
    static const char *const names[] = {"sceNetCtlInit", "sceNetCtlGetInfo"};
    /* It has no number of its own to load it by: it comes with the title, or by its file. */
    if (!title_module(0, "libSceNetCtl", names, network, 2)) {
        static const char *const files[] = {"libSceNetCtl.sprx", "/system/common/lib/libSceNetCtl.sprx"};
        for (int i = 0, module = -1; i < 2 && module < 0; i++) {
            module = sceKernelLoadStartModule(files[i], 0, NULL, 0, NULL, NULL);
            fprintf(stderr, "%s: %#x\n", files[i], (unsigned)module);
        }
        title_module(0, "libSceNetCtl", names, network, 2);
    }
    if (network[0])
        ((int (*)(void))(uintptr_t)network[0])();
}

int title_name_servers(char (*servers)[16], int room)
{
    static pthread_once_t once = PTHREAD_ONCE_INIT;
    static int told;
    pthread_once(&once, find_network);
    int (*get)(int, void *) = (int (*)(int, void *))(uintptr_t)network[1];
    int count = 0, result = -1;
    for (int code = INFO_PRIMARY_DNS; get && code <= INFO_SECONDARY_DNS && count < room; code++) {
        /* The console's union of every answer, with room to spare. */
        char info[1024] = {0};
        result = get(code, info);
        if (result != 0 || !info[0])
            continue;
        memcpy(servers[count], info, 15);
        servers[count++][15] = 0;
    }
    if (!__atomic_exchange_n(&told, 1, __ATOMIC_RELAXED))
        fprintf(stderr, "Name servers of the console: %d (%#x)\n", count, (unsigned)result);
    return count;
}

/* Everything of an answer is one piece of memory. */
struct found {
    struct addrinfo info;
    struct sockaddr_in address;
};

void title_freeaddrinfo(struct addrinfo *info)
{
    while (info) {
        struct addrinfo *next = info->ai_next;
        free(info);
        info = next;
    }
}

int title_getaddrinfo(const char *node, const char *service, const struct addrinfo *hints, struct addrinfo **result)
{
    int flags = hints ? hints->ai_flags : 0;
    long port = 0;
    *result = NULL;
    if (!node && !service)
        return EAI_NONAME;
    if (hints && hints->ai_family != AF_UNSPEC && hints->ai_family != AF_INET)
        return EAI_FAMILY;
    if (service) {
        char *end;
        port = strtol(service, &end, 10);
        if (end == service || *end || port < 0 || port > 65535)
            return EAI_SERVICE;
    }
    uint8_t addresses[ADDRESSES][4] = {{0}};
    int count = 1;
    if (!node || strcmp(node, "localhost") == 0) {
        uint32_t own = htonl(!node && (flags & AI_PASSIVE) ? INADDR_ANY : INADDR_LOOPBACK);
        memcpy(addresses[0], &own, 4);
    } else {
        count = title_lookup(node, addresses, ADDRESSES, flags & AI_NUMERICHOST);
    }
    if (count <= 0)
        return count < 0 ? EAI_AGAIN : EAI_NONAME;
    struct addrinfo **next = result;
    for (int i = 0; i < count; i++) {
        struct found *found = calloc(1, sizeof *found);
        if (!found) {
            title_freeaddrinfo(*result);
            *result = NULL;
            return EAI_MEMORY;
        }
        found->address.sin_len = sizeof found->address;
        found->address.sin_family = AF_INET;
        found->address.sin_port = htons((uint16_t)port);
        memcpy(&found->address.sin_addr, addresses[i], 4);
        found->info.ai_family = AF_INET;
        found->info.ai_socktype = hints && hints->ai_socktype ? hints->ai_socktype : SOCK_STREAM;
        found->info.ai_protocol = hints ? hints->ai_protocol : 0;
        found->info.ai_addrlen = sizeof found->address;
        found->info.ai_addr = (struct sockaddr *)&found->address;
        *next = &found->info;
        next = &found->info.ai_next;
    }
    return 0;
}
