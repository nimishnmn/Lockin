#!/bin/zsh
# Builds dist/Lockin.apk. Needs the Android SDK, its NDK, Java and Kotlin.  ./apk.sh [debug]
set -e
cd "${0:A:h}"
export ANDROID_HOME=${ANDROID_HOME:-$HOME/Library/Android/sdk}
export JAVA_HOME=${JAVA_HOME:-/opt/homebrew/opt/openjdk@21/libexec/openjdk.jdk/Contents/Home}
export PATH=$JAVA_HOME/bin:$PATH
BT=$ANDROID_HOME/build-tools/36.0.0 JAR=$ANDROID_HOME/platforms/android-36/android.jar
NB=$ANDROID_HOME/ndk/28.2.13676358/toolchains/llvm/prebuilt/darwin-x86_64/bin
T=aarch64-linux-android ABI=arm64-v8a
RUNE=$(ls -d ~/.cargo/git/checkouts/rune-*/fe9b5cf | head -1)
VER=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
CODE=$(echo $VER | awk -F. '{print $1*10000+$2*100+$3}')
export CC_aarch64_linux_android=$NB/${T}26-clang AR_aarch64_linux_android=$NB/llvm-ar CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER=$NB/${T}26-clang
KIND=release; [[ $1 = debug ]] && KIND=debug
FLAG=(); [[ $KIND = release ]] && FLAG=(--release)
(cd android && cargo build --target $T $FLAG --message-format short 2>&1 | tee target/apk.log | grep -E "error|Finished" || true; grep -q "Finished" target/apk.log)
SO=android/target/$T/$KIND/liblockin_android.so
[[ -f $SO ]] || { echo "no library"; exit 1; }
O=android/target/apk; rm -rf $O; mkdir -p $O/dex $O/in/lib/$ABI dist
$BT/aapt2 compile --dir android/res -o $O/res.zip
$BT/aapt2 link -I $JAR --manifest android/AndroidManifest.xml --version-name $VER --version-code $CODE --java $O/gen --auto-add-overlay -o $O/raw.apk $O/res.zip
# Rune's Kotlin side and ours; only rebuilt when one of them changed
K=($RUNE/crates/rune/android/src/main/java/dev/rune/*.kt android/kotlin/*.kt)
R=$O/gen/com/epicn/lockin/R.java
SUM=$(cat $K $R $JAR(N) | shasum | cut -c1-16); C=android/target/kt-$SUM
if [[ ! -f $C/classes.dex ]]; then
  rm -rf android/target/kt-*(N); mkdir -p $C
  javac -nowarn --release 11 -cp $JAR -d $O/r $R
  jar cf $O/r.jar -C $O/r .
  kotlinc -nowarn -cp $JAR:$O/r.jar -jvm-target 11 -d $O/k.jar $K
  KH=$(cd "$(dirname "$(readlink -f "$(command -v kotlinc)")")/.." && pwd)
  STD=$(ls $KH/lib/kotlin-stdlib.jar $KH/libexec/lib/kotlin-stdlib.jar 2>/dev/null | head -1)
  java -cp $BT/lib/d8.jar com.android.tools.r8.R8 --release --lib $JAR --min-api 26 --output $C --pg-conf $RUNE/crates/rune/android/proguard-rules.pro --pg-conf android/keep.pro $O/k.jar $O/r.jar $STD
fi
cp $C/classes*.dex $O/in/
$NB/llvm-strip --strip-all -o $O/in/lib/$ABI/liblockin_android.so $SO
cp android/parts/lib/$ABI/*.so $O/in/lib/$ABI/
(cd $O/in && zip -q -9 ../raw.apk classes*.dex lib/$ABI/*)
$BT/zipalign -f -P 16 4 $O/raw.apk $O/ok.apk
# the key stays outside the source: every later version must be signed with the same one, or phones refuse the update
KD="$HOME/Library/Application Support/Lockin signing"; KS="$KD/android.keystore"
if [[ ! -f $KS ]]; then
  mkdir -p $KD; chmod 700 $KD
  (umask 077; openssl rand -hex 24 > "$KD/android.pass")
  keytool -genkeypair -noprompt -keystore $KS -storepass:file "$KD/android.pass" -alias lockin -keyalg RSA -keysize 3072 -validity 20000 -dname "CN=Lockin" 2>/dev/null
fi
$BT/apksigner sign --ks $KS --ks-pass "file:$KD/android.pass" --out dist/Lockin.apk $O/ok.apk
rm -f dist/Lockin.apk.idsig
$BT/apksigner verify dist/Lockin.apk && ls -la dist/Lockin.apk
