// swift-tools-version: 6.0
import PackageDescription

let package = Package(
    name: "MacClean",
    platforms: [
        .macOS(.v14)
    ],
    products: [
        .executable(name: "MacClean", targets: ["MacClean"])
    ],
    targets: [
        .executableTarget(
            name: "MacClean",
            path: "Sources/MacClean"
        ),
        .testTarget(
            name: "MacCleanTests",
            dependencies: ["MacClean"],
            path: "Tests/MacCleanTests"
        )
    ]
)
