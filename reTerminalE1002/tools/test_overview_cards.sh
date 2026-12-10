#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
test_dir=$(mktemp -d "${TMPDIR:-/tmp}/e1002-cards.XXXXXX")
trap 'rm -rf "$test_dir"' EXIT HUP INT TERM
${CC:-clang} -std=c11 -D_POSIX_C_SOURCE=200809L -g -Wall -Wextra -Werror -fsanitize=address,undefined \
 -I main -Dcolor_text=overview_cards_text -c main/dashboard.c -o "$test_dir/dashboard.o"
${CC:-clang} -std=c11 -D_POSIX_C_SOURCE=200809L -g -Wall -Wextra -Werror -fsanitize=address,undefined \
 -I main -I components/cjson tests/test_overview_cards.c "$test_dir/dashboard.o" \
 main/color_canvas.c main/fonts.c main/logos.c main/icons.c main/lunar.c main/privacy.c \
 main/usage.c components/cjson/cJSON.c -lm -o "$test_dir/test"
"$test_dir/test"
