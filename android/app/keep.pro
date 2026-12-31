# What R8 can't see is used. Names stay as they are: the source is open and a crash report should read.
-dontobfuscate
# JNA and the UniFFI bindings go by names and field order
-keep class com.sun.jna.** { *; }
-keep class * implements com.sun.jna.** { *; }
-keep class uniffi.rela.** { *; }
-dontwarn java.awt.**
# called from Rust
-keep class org.rustls.platformverifier.** { *; }
