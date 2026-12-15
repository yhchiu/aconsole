#!/bin/sh
# Check the real binary, then exercise the rejection paths without changing it.
set -eu
cd "$(dirname "$0")/.."
bin=${1:?usage: test-linux-abi.sh EXECUTABLE}
sh tools/check-linux-abi.sh "$bin"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
LC_ALL=C readelf -W -h -l -d -V -- "$bin" >"$work/original"
cat >"$work/readelf" <<'STUB'
#!/bin/sh
cat "$ABI_FIXTURE"
STUB
chmod +x "$work/readelf"
export PATH="$work:$PATH" ABI_FIXTURE="$work/changed"
reject() {
    sed -E "$1" "$work/original" >"$ABI_FIXTURE"
    if sh tools/check-linux-abi.sh "$bin" >/dev/null; then
        echo "Unexpectedly accepted $1" >&2
        exit 1
    fi
}
reject 's/Name: GLIBC_[0-9.]+/Name: GLIBC_2.29/'
reject 's/Name: GLIBC_[0-9.]+/Name: GLIBC_2.28.1/'
reject 's/Name: GLIBC_[0-9.]+/Name: GLIBC_ABI_DT_RELR/'
reject '/Name: GLIBC_/d'
reject '/Requesting program interpreter/d'
reject 's/X86-64/AArch64/'
reject '/\(NEEDED\)/s/libm\.so\.6/libunexpected.so.1/'
sed -E 's/Name: GLIBC_[0-9.]+/Name: GLIBC_2.28/' "$work/original" >"$ABI_FIXTURE"
sh tools/check-linux-abi.sh "$bin" >/dev/null
