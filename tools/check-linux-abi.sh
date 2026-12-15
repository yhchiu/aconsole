#!/bin/sh
# Check the actual executable, including weak symbol version requirements.
set -eu
export LC_ALL=C
elf=${1:?usage: check-linux-abi.sh EXECUTABLE}
info=$(readelf -W -h -l -d -V -- "$elf")
printf '%s\n' "$info" | awk '
    /Class:.*ELF64/ { bits=1 }
    /Machine:.*X86-64/ { arch=1 }
    /Requesting program interpreter: \/lib64\/ld-linux-x86-64.so.2\]/ { loader=1 }
    /\((RPATH|RUNPATH)\)/ { print "Unexpected library path", $0; bad=1 }
    /\(NEEDED\)/ {
        lib=$NF
        gsub(/[][]/, "", lib)
        print "NEEDED", lib
        if (lib == "libc.so.6") libc=1
        if (lib !~ /^(libc\.so\.6|libm\.so\.6|libutil\.so\.1|libdl\.so\.2|libpthread\.so\.0|librt\.so\.1|libgcc_s\.so\.1|ld-linux-x86-64\.so\.2)$/) {
            print "Unexpected runtime dependency", lib
            bad=1
        }
    }
    /Name: GLIBC_/ {
        v=$3
        sub(/^GLIBC_/, "", v)
        split(v, parts, ".")
        if (v !~ /^2\.[0-9]+(\.[0-9]+)?$/ || parts[2]+0 > 28 || (parts[2]+0 == 28 && parts[3]+0 > 0)) {
            print "Unsupported version", $3
            bad=1
        }
        if (!highest || parts[2]+0 > minor || (parts[2]+0 == minor && parts[3]+0 > patch)) {
            highest=v
            minor=parts[2]+0
            patch=parts[3]+0
        }
    }
    END {
        if (!bits || !arch || !loader || !libc || !highest) {
            print "Expected a dynamic x86-64 glibc executable with versioned imports"
            bad=1
        }
        if (highest) print "Highest requirement: GLIBC_" highest
        exit bad
    }'
