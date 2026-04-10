#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#define MAX_SIZE 256

// NOTE: Validates non-null, non-empty input
int validate(const char *input) {
    return input != NULL && strlen(input) > 0;
}

int process(const char *input) {
    if (!validate(input)) {
        return -1;
    }
    printf("%s\n", input);
    return 0;
}

int main(int argc, char *argv[]) {
    int rc = process("hello");
    return rc;
}

