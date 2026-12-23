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
        // Zero-Rust C99 embeddable Flow runtime compiled directly from runtime/c_embed/*.c.
        .target(
            name: "CFlowRuntime",
            path: "Sources/CFlowRuntime",
            publicHeadersPath: ".",
            cSettings: [
                .define("_POSIX_C_SOURCE", to: "200809L"),
                .headerSearchPath("../../../../include"),
                .headerSearchPath("../../../../runtime/c_embed"),
                .unsafeFlags(["-std=c99", "-O2"]),
            ],
            linkerSettings: [
                .linkedLibrary("pthread"),
            ]
        ),
        .target(
            name: "FlowKit",
            dependencies: ["CFlowRuntime"],
            path: "Sources/FlowKit"
        ),
    ]
)
