/*
 * A title's start, before Rust's: the log, the crash report, the environment and the arguments the
 * launcher gives the game elsewhere (docs/ps5.md).
 *
 * Everything the player owns is under HOME. The loader has to give the title access to /data.
 */
#include <errno.h>
#include <fcntl.h>
#include <signal.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <sys/uio.h>
#include <unistd.h>

#include <ps5platform/memory.h>

#define HOME "/data/horizon"

/* Where the console loaded the executable, whose linked addresses start at 0 (link.py). */
extern const char title_image[] __attribute__((visibility("hidden")));
extern const char title_code_end[] __attribute__((visibility("hidden")));

int sceKernelUsleep(uint32_t microseconds);
int sceSystemServiceHideSplashScreen(void);
int sceSystemServiceLoadExec(const char *path, const char *const *argv);
int sceKernelSendNotificationRequest(int device, void *request, size_t size, int blocking);

/* A message in the corner of the screen: all a player sees when the title fails this early. */
static void notify(const char *message)
{
    static uint8_t request[0xc30];
    memset(request, 0, sizeof request);
    snprintf((char *)request + 0x2d, 1024, "%s", message);
    sceKernelSendNotificationRequest(0, request, sizeof request, 0);
}

/* The console refuses dup2, so the log can't take the place of descriptors 1 and 2. The title is linked
 * with --wrap=write and --wrap=writev, and what goes to those two goes to the log here. */
static int log_file = -1;

ssize_t __real_write(int file, const void *bytes, size_t length);
ssize_t __real_writev(int file, const struct iovec *parts, int count);

static int redirected(int file)
{
    return (file == STDOUT_FILENO || file == STDERR_FILENO) && log_file >= 0 ? log_file : file;
}

ssize_t __wrap_write(int file, const void *bytes, size_t length)
{
    return __real_write(redirected(file), bytes, length);
}

ssize_t __wrap_writev(int file, const struct iovec *parts, int count)
{
    return __real_writev(redirected(file), parts, count);
}

static void on_crash(int signal_number, siginfo_t *info, void *context)
{
    /* The console returns from _exit here, so the fault is left to happen again without a handler:
     * the system then ends the title and reports it too. */
    signal(signal_number, SIG_DFL);

    /* The console's machine context, not FreeBSD's: the payload SDK's ps5platform/context.h. */
    const uint64_t *words = context;
    uint64_t rip = words[0xe0 / 8], rsp = words[0xf8 / 8];
    char text[256];
    int length = snprintf(text, sizeof text,
                          "Horizon crashed: signal %d at image+0x%llx, address %p, rsp 0x%llx\n",
                          signal_number, (unsigned long long)(rip - (uint64_t)title_image), info->si_addr,
                          (unsigned long long)rsp);
    if (length > 0)
        (void)!write(STDERR_FILENO, text, strlen(text));
    notify(text);

    /* What the stack holds of the title's own code: the calls that led here, and stale ones between. */
    const uint64_t *stack = (const uint64_t *)(rsp & ~7ull);
    for (int i = 0, found = 0; i < 4096 && found < 40; i++) {
        if (stack[i] < (uint64_t)title_image || stack[i] >= (uint64_t)title_code_end)
            continue;
        found++;
        length = snprintf(text, sizeof text, "  image+0x%llx\n",
                          (unsigned long long)(stack[i] - (uint64_t)title_image));
        (void)!write(STDERR_FILENO, text, (size_t)length);
    }
}

/* Every function the title imports, from link.py: one the console doesn't have is null, and the first call
 * of it would end the title without saying which it was. */
void each_import(void (*visit)(const char *name, const void *address));
static void report_missing(const char *name, const void *address)
{
    if (!address)
        fprintf(stderr, "This console has no %s\n", name);
}

static void report_crashes(void)
{
    /* A stack of its own, so an overflowed one is reported too. */
    static uint8_t stack[64 * 1024] __attribute__((aligned(16)));
    stack_t alternate = {.ss_sp = stack, .ss_size = sizeof stack};
    sigaltstack(&alternate, NULL);

    struct sigaction action = {.sa_sigaction = on_crash, .sa_flags = SA_SIGINFO | SA_ONSTACK};
    sigemptyset(&action.sa_mask);
    static const int signals[] = {SIGSEGV, SIGBUS, SIGILL, SIGFPE, SIGABRT, SIGSYS, SIGTRAP};
    for (size_t i = 0; i < sizeof signals / sizeof *signals; i++)
        sigaction(signals[i], &action, NULL);
}

/* The game ends itself when it can't go on, and says why only on its error output, which a player
 * on a console never sees: show the end of the log. */
__attribute__((noreturn)) void __wrap_exit(int status)
{
    fflush(NULL);
    if (status != 0) {
        char text[600];
        int length = snprintf(text, sizeof text, "Horizon stopped (code %d)\n", status);
        int log = open(HOME "/title.log", O_RDONLY);
        if (log >= 0) {
            off_t room = (off_t)sizeof text - 1 - length, size = lseek(log, 0, SEEK_END);
            lseek(log, size > room ? size - room : 0, SEEK_SET);
            ssize_t got = read(log, text + length, (size_t)room);
            text[length + (got > 0 ? got : 0)] = 0;
            close(log);
        }
        notify(text);
    }
    /* The console ends a title that calls exit() with SIGSYS, as a crash. The shell closes it properly,
     * a moment after it is asked to. */
    sceSystemServiceLoadExec("exit", NULL);
    for (;;)
        sceKernelUsleep(100000);
}

/* The title's runtime calls this when main returns. */
void catchReturnFromMain(int status)
{
    __wrap_exit(status);
}

static void open_log(void)
{
    rename(HOME "/title.log", HOME "/title.log.old");
    /* O_SYNC: a line is on the disk before the next one starts, so the log says how far the title got
     * even when it takes the whole console down. */
    int log = open(HOME "/title.log", O_WRONLY | O_CREAT | O_TRUNC | O_APPEND | O_SYNC, 0666);
    if (log < 0) {
        char text[160];
        snprintf(text, sizeof text, "Horizon can't write to " HOME " (error %d)", errno);
        notify(text);
        return;
    }
    fchmod(log, 0666);
    log_file = log;
    /* C's streams write inside the C library, past the wrap: the driver reports through them. */
    FILE *stream = fdopen(log, "a");
    if (stream) {
        setvbuf(stream, NULL, _IOLBF, 0);
        stdout = stderr = stream;
    }
}

/* The prepared game files: beside the player's own, or where a homebrew loader keeps its titles, as the
 * folder of that name or inside the title's. Without any there is nothing to start. */
static char *find_resources(void)
{
    static char *const places[] = {
        HOME "/resources", "/data/homebrew/horizon/resources", "/app0/resources",
    };
    for (size_t i = 0; i < sizeof places / sizeof *places; i++) {
        char marker[128];
        snprintf(marker, sizeof marker, "%s/horizon-resources.json", places[i]);
        if (access(marker, R_OK) == 0) {
            fprintf(stderr, "Game files: %s\n", places[i]);
            return places[i];
        }
        fprintf(stderr, "No game files in %s: %s\n", places[i], strerror(errno));
    }
    fprintf(stderr, "No game files. Prepare them on a PC and copy them to " HOME "/resources: "
            "github.com/canersin/prospero-horizon\n");
    __wrap_exit(1);
}

/* Linked with --wrap=main: the first is what the title's runtime calls, the second Rust's. */
int __real_main(int argc, char **argv, char **envp);

int __wrap_main(int argc, char **argv, char **envp)
{
    (void)argc;
    (void)argv;
    report_crashes();
    mkdir(HOME, 0777);
    mkdir(HOME "/tmp", 0777);
    /* Whatever the umask took: the console's FTP server, another process, has to reach the log. */
    chmod(HOME, 0777);
    open_log();
    setenv("HOME", HOME, 1);
    setenv("HORIZON_HOME", HOME, 1);
    setenv("TMPDIR", HOME "/tmp", 1);
    /* The console's GPU has no mesh shaders of its own, the driver emulates them: don't measure them
     * against ordinary draws at every first start. */
    setenv("HORIZON_MESH_SHADER", "0", 1);
    fprintf(stderr, "Title started, splash screen hidden: %d\n", sceSystemServiceHideSplashScreen());
    each_import(report_missing);

    static char *arguments[] = {
        "horizon-client", "--home", HOME, "--game-dir", HOME, "--resources", NULL,
        "--fullscreen", NULL,
    };
    struct ps5_memory_stats memory;
    if (ps5_memory_query(&memory))
        fprintf(stderr, "Memory free: %llu MiB direct, %llu MiB flexible\n",
                (unsigned long long)memory.free_bytes >> 20, (unsigned long long)memory.flexible_bytes >> 20);
    if (chdir(HOME) != 0)
        fprintf(stderr, "Can't work in " HOME ": %s\n", strerror(errno));
    arguments[6] = find_resources();
    return __real_main(sizeof arguments / sizeof *arguments - 1, arguments, envp);
}
