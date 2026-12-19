import AppKit
import SwiftUI

@main
struct MacCleanApp: App {
    @StateObject private var vm = AppViewModel()

    init() {
        NSApplication.shared.setActivationPolicy(.regular)
        NSApplication.shared.activate(ignoringOtherApps: true)
    }

    var body: some Scene {
        WindowGroup("MacClean") {
            ContentView(vm: vm)
        }
        .commands {
            CommandGroup(replacing: .newItem) {}
        }
    }
}
