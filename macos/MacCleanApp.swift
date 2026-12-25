import AppKit
import SwiftUI

private let cliSubcommands: Set<String> = [
    "help", "-h", "--help",
    "-V", "--version",
    "scan", "clean", "autoclean", "check", "--worker"
]

private func runCoreCLIIfRequested() {
    let args = Array(CommandLine.arguments.dropFirst())
    guard let first = args.first, cliSubcommands.contains(first) else {
        return
    }
    guard let coreURL = CoreClient.locateCoreExecutable() else {
        fputs("[MacClean] Missing macclean-core helper binary.\n", stderr)
        exit(1)
    }
    let proc = Process()
    proc.executableURL = coreURL
    proc.arguments = args
    var env = ProcessInfo.processInfo.environment
    env["MACCLEAN_LAUNCH_PATH"] = CommandLine.arguments[0]
    proc.environment = env
    do {
        try proc.run()
        proc.waitUntilExit()
        exit(proc.terminationStatus)
    } catch {
        fputs("[MacClean] Failed to run macclean-core: \(error.localizedDescription)\n", stderr)
        exit(1)
    }
}

@main
struct MacCleanApp: App {
    @NSApplicationDelegateAdaptor(AppDelegate.self) var appDelegate
    @StateObject private var viewModel = MacCleanViewModel()

    init() {
        runCoreCLIIfRequested()
        NSWindow.allowsAutomaticWindowTabbing = false
    }

    var body: some Scene {
        Window("MacClean", id: "main") {
            ContentView(viewModel: viewModel)
                .onAppear {
                    appDelegate.viewModel = viewModel
                }
        }
        .defaultSize(width: 960, height: 640)
        .commands {
            CommandGroup(replacing: .appSettings) {
                Button("Settings...") {
                    viewModel.showSettings = true
                }
                .keyboardShortcut(",", modifiers: .command)
            }
            CommandGroup(replacing: .newItem) {
                Button("Rescan Watched Folders") {
                    viewModel.scanNow()
                }
                .keyboardShortcut("r", modifiers: .command)
                .disabled(viewModel.isScanning || viewModel.isCleaning || viewModel.config.watchedFolders.isEmpty)

                Button("Filter Repositories") {
                    viewModel.isSearchExpanded = true
                }
                .keyboardShortcut("f", modifiers: .command)

                Divider()

                Button("Select All Targets") {
                    viewModel.toggleAllTargetsSelection()
                }
                .keyboardShortcut("a", modifiers: .command)

                Button("Clean Selected...") {
                    viewModel.showConfirmClean = true
                }
                .keyboardShortcut(.delete, modifiers: .command)
                .disabled(!viewModel.hasSelection || viewModel.isScanning || viewModel.isCleaning)
            }
        }
    }
}

final class AppDelegate: NSObject, NSApplicationDelegate {
    weak var viewModel: MacCleanViewModel?

    func applicationDidFinishLaunching(_ notification: Notification) {
        NSApp.setActivationPolicy(.regular)
        NSApp.activate(ignoringOtherApps: true)
    }

    func applicationShouldTerminateAfterLastWindowClosed(_ sender: NSApplication) -> Bool {
        true
    }

    func applicationWillTerminate(_ notification: Notification) {
        viewModel?.core.shutdown()
    }
}
