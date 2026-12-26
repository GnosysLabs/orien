// Copyright 2019. The Tari Project
//
// Redistribution and use in source and binary forms, with or without modification, are permitted provided that the
// following conditions are met:
//
// 1. Redistributions of source code must retain the above copyright notice, this list of conditions and the following
// disclaimer.
//
// 2. Redistributions in binary form must reproduce the above copyright notice, this list of conditions and the
// following disclaimer in the documentation and/or other materials provided with the distribution.
//
// 3. Neither the name of the copyright holder nor the names of its contributors may be used to endorse or promote
// products derived from this software without specific prior written permission.
//
// THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS" AND ANY EXPRESS OR IMPLIED WARRANTIES,
// INCLUDING, BUT NOT LIMITED TO, THE IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
// DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT HOLDER OR CONTRIBUTORS BE LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL,
// SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR
// SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND ON ANY THEORY OF LIABILITY,
// WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE
// USE OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.

use std::env;

use cmake::Config;

#[allow(clippy::too_many_lines)]
fn main() {
    println!("cargo:rerun-if-changed=src/batch.c");
    println!("cargo:rerun-if-env-changed=RANDOMX_DIR");
    let source = std::path::PathBuf::from(env::var_os("RANDOMX_DIR").unwrap_or_else(|| "RandomX".into()));
    println!("cargo:rerun-if-changed={}", source.join("src/randomx.h").display());
    // The shim only depends on RandomX's public API, including for external source trees.
    cc::Build::new().file("src/batch.c").include(source.join("src")).compile("orien_batch");
    let mut config = Config::new(source);
    config.define("DARCH", "native");
    // With Visual Studio, the cmake crate replaces CMake's own release flags
    // (/O2 /Ob2 /DNDEBUG) with a list that leaves optimization out, so RandomX
    // was built unoptimized and mined at down to half speed. Ask for it here:
    // flags given this way are passed on as they are.
    if env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") && env::var("OPT_LEVEL").as_deref() != Ok("0") {
        for flag in ["/O2", "/Ob2", "/DNDEBUG"] {
            config.cflag(flag).cxxflag(flag);
        }
    }
    // Android: CMake builds with the NDK's own toolchain file.
    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("android") {
        let ndk = ["NDK_HOME", "ANDROID_NDK_HOME", "ANDROID_NDK_ROOT", "ANDROID_NDK"]
            .iter()
            .find_map(|name| env::var(name).ok())
            .expect("set NDK_HOME to the Android NDK");
        let abi = match env::var("CARGO_CFG_TARGET_ARCH").as_deref() {
            Ok("aarch64") => "arm64-v8a",
            Ok("arm") => "armeabi-v7a",
            Ok("x86") => "x86",
            _ => "x86_64",
        };
        config
            .define("CMAKE_TOOLCHAIN_FILE", format!("{ndk}/build/cmake/android.toolchain.cmake"))
            .define("ANDROID_ABI", abi)
            .define("ANDROID_PLATFORM", "android-24");
    }
    let randomx_path = config.build();

    println!("cargo:rustc-link-search=native={}/lib64", randomx_path.display());
    println!("cargo:rustc-link-search=native={}/lib", randomx_path.display());
    println!("cargo:rustc-link-lib=static=randomx");
    println!("cargo:rerun-if-env-changed=NDK_HOME");
    let target_os = env::var("CARGO_CFG_TARGET_OS").unwrap_or("linux".to_string());
    let dylib_name = match target_os.as_str() {
        "freebsd" | "macos" | "ios" => "c++", // FreeBSD, macOS and iOS use "c++"
        "windows" => "msvcrt",                // Use MSVC runtime on Windows
        _ => "stdc++",                        // Default for other systems (Linux, etc.)
    };
    if target_os == "android" {
        // The NDK's C++ library, built in (Android apps carry no shared
        // copy), and the compiler's helpers: RandomX's JIT clears the
        // processor's instruction cache with __clear_cache, which lives
        // there. Copied to a folder of their own: the NDK's library folder
        // also holds a static libc, which must never be linked in.
        let ndk = ["NDK_HOME", "ANDROID_NDK_HOME", "ANDROID_NDK_ROOT", "ANDROID_NDK"].iter().find_map(|name| env::var(name).ok()).unwrap_or_default();
        let (triple, builtins) = match env::var("CARGO_CFG_TARGET_ARCH").as_deref() {
            Ok("aarch64") => ("aarch64-linux-android", "aarch64"),
            Ok("arm") => ("arm-linux-androideabi", "arm"),
            Ok("x86") => ("i686-linux-android", "i686"),
            _ => ("x86_64-linux-android", "x86_64"),
        };
        let own = std::path::PathBuf::from(env::var("OUT_DIR").expect("cargo sets OUT_DIR")).join("android-libs");
        std::fs::create_dir_all(&own).expect("making a folder in OUT_DIR");
        for host in ["darwin-x86_64", "linux-x86_64", "windows-x86_64"] {
            let prebuilt = std::path::PathBuf::from(format!("{ndk}/toolchains/llvm/prebuilt/{host}"));
            for name in ["libc++_static.a", "libc++abi.a"] {
                let _ = std::fs::copy(prebuilt.join("sysroot/usr/lib").join(triple).join(name), own.join(name));
            }
            for version in std::fs::read_dir(prebuilt.join("lib/clang")).into_iter().flatten().flatten() {
                let name = format!("libclang_rt.builtins-{builtins}-android.a");
                let _ = std::fs::copy(version.path().join("lib/linux").join(&name), own.join(&name));
            }
        }
        println!("cargo:rustc-link-search=native={}", own.display());
        println!("cargo:rustc-link-lib=static=c++_static");
        println!("cargo:rustc-link-lib=static=c++abi");
        println!("cargo:rustc-link-lib=static=clang_rt.builtins-{builtins}-android");
    } else {
        println!("cargo:rustc-link-lib=dylib={}", dylib_name);
    }

    if cfg!(target_os = "windows") {
        println!("cargo:rustc-link-lib=advapi32");
    }
}
