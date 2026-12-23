// swift-tools-version: 5.9
import PackageDescription

let package = Package(
    name: "FlowKit",
    platforms: [
        .iOS(.v15),
        .macOS(.v13),
    ],
    products: [
        .library(
            name: "FlowKit",
            targets: ["FlowKit"]
        ),
    ],
    targets: [
        // C module exposing include/flow_runtime.h to Swift.
        // When distributing as an XCFramework, replace this systemLibrary target
        // with a .binaryTarget pointing to FlowRuntime.xcframework produced by
        // mobile/ios/build-xcframework.sh.
        .systemLibrary(
            name: "CFlowRuntime",
            path: "Sources/CFlowRuntime"
        ),
        .target(
            name: "FlowKit",
            dependencies: ["CFlowRuntime"],
            path: "Sources/FlowKit",
            linkerSettings: [
                .linkedLibrary("flow"),
            ]
        ),
    ]
)
