# The C++ runtime and headers, in the order the build needs them

The OS build needs some of these *before* there is a sysroot, which is why the headers are their own script:

```sh
tools/port/provision/cxx/make-libcxx-headers.sh   # patched libc++ headers (no sysroot needed)
tools/port/provision/serenity-host.sh             # driver wrappers point at those headers
tools/port/patch-serenity.sh
tools/port/provision/make-jakt.sh                 # needs the host clang, not the sysroot
tools/port/build-os.sh                            # sysroot, kernel, userland, image
tools/port/provision/cxx/make-cxx-runtime.sh      # builtins, libc++abi, unwind.o, linker wrapper
```

`make-cxx-runtime.sh` runs the headers step itself, so running it alone is safe; the split exists so the OS
build can be configured and built first.
