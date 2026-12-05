Pod::Spec.new do |s|
  s.name           = 'RiftTerm'
  s.version        = '0.1.0'
  s.summary        = 'The Rift terminal view: the Rust core (crates/rift-mobile) drawing with wgpu into a Metal layer'
  s.description    = 'A native terminal view whose rows, history and scrolling live on the phone'
  s.author         = ''
  s.homepage       = 'https://github.com/botjaeger/rift'
  s.license        = 'MIT'
  s.platforms      = { :ios => '16.4' }
  s.swift_version  = '5.9'
  s.source         = { git: '' }
  s.static_framework = true

  s.dependency 'ExpoModulesCore'

  # librift_mobile.a per SDK, built by crates/rift-mobile/build-ios.sh into
  # RiftMobile.xcframework. Linked by path into the app: the pod's
  # "[CP] Copy XCFrameworks" phase does not run under Xcode 27, so a
  # vendored_frameworks link finds no library.
  s.preserve_paths = 'RiftMobile.xcframework/**', 'RiftMobileCore/**'
  core = '"${PODS_ROOT}/../../modules/rift-term/ios/RiftMobile.xcframework'
  s.user_target_xcconfig = {
    'OTHER_LDFLAGS[sdk=iphoneos*]' => "$(inherited) -L#{core}/ios-arm64\" -lrift_mobile",
    'OTHER_LDFLAGS[sdk=iphonesimulator*]' => "$(inherited) -L#{core}/ios-arm64-simulator\" -lrift_mobile",
    # the core is built for arm64 simulators only (Apple silicon Macs)
    'EXCLUDED_ARCHS[sdk=iphonesimulator*]' => 'x86_64',
  }
  s.frameworks = 'Metal', 'QuartzCore'
  s.libraries = 'c++'

  # the core's C API as the Swift module RiftMobileCore (header copied in by
  # build-ios.sh)
  s.pod_target_xcconfig = {
    'DEFINES_MODULE' => 'YES',
    'SWIFT_INCLUDE_PATHS' => '$(PODS_TARGET_SRCROOT)/RiftMobileCore',
  }

  s.source_files = "*.{h,m,mm,swift}"
end
