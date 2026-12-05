# The Rust side (collab-bridge) for iOS: cargokit builds it as a static library before the plugin compiles, and the app links all
# of it (-force_load) so the Dart FFI calls find their symbols in the process.
Pod::Spec.new do |s|
  s.name             = 'rust_lib_collab'
  s.version          = '0.0.1'
  s.summary          = 'The SongNotes collab Rust library for iOS.'
  s.homepage         = 'https://songnotes.weirdbrains.com'
  s.license          = { :file => '../cargokit/LICENSE' }
  s.author           = { 'Weird Brains' => 'michael@weirdbrains.com' }
  s.source           = { :path => '.' }
  s.source_files     = 'Classes/**/*'
  s.dependency 'Flutter'
  s.platform         = :ios, '13.0'
  s.swift_version    = '5.0'
  # What the Rust code links against: cpal's audio units and session, the C++ runtime (signalsmith-stretch), networking.
  s.frameworks       = 'AudioToolbox', 'AVFoundation', 'CoreAudio', 'CoreFoundation', 'Security', 'SystemConfiguration'
  s.libraries        = 'c++'
  s.script_phase = {
    :name => 'Build Rust library',
    :script => 'sh "$PODS_TARGET_SRCROOT/../cargokit/build_pod.sh" ../../../crates/collab-bridge collab_bridge',
    :execution_position => :before_compile,
    :input_files => ['${BUILT_PRODUCTS_DIR}/cargokit_phony'],
    :output_files => ["${BUILT_PRODUCTS_DIR}/libcollab_bridge.a"],
  }
  s.pod_target_xcconfig = {
    'DEFINES_MODULE' => 'YES',
    'EXCLUDED_ARCHS[sdk=iphonesimulator*]' => 'i386',
    'OTHER_LDFLAGS' => '-force_load ${BUILT_PRODUCTS_DIR}/libcollab_bridge.a',
  }
end
