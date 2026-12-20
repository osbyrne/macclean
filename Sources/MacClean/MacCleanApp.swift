import AppKit
import SwiftUI

@MainActor
final class AppDelegate: NSObject, NSApplicationDelegate, ObservableObject {
    var openSettings: OpenSettingsAction?

    func applicationDockMenu(_ sender: NSApplication) -> NSMenu? {
        let menu = NSMenu()
        let settings = menu.addItem(withTitle: "Settings…", action: #selector(showSettings), keyEquivalent: "")
        settings.target = self
        return menu
    }

    @objc private func showSettings() {
        NSApp.activate()
        openSettings?()
    }
}

@main
struct MacCleanApp: App {
    @NSApplicationDelegateAdaptor(AppDelegate.self) private var delegate
    @StateObject private var vm = AppViewModel()

    init() {
        UserDefaults.standard.register(defaults: ["NSInitialToolTipDelay": 250])
        NSApplication.shared.setActivationPolicy(.regular)
        NSApplication.shared.activate(ignoringOtherApps: true)
    }

    var body: some Scene {
        WindowGroup("MacClean") {
            ContentView(vm: vm)
                .environmentObject(delegate)
        }
        .commands {
            CommandGroup(replacing: .newItem) {}
        }

        Settings {
            SettingsView(vm: vm)
        }
    }
}
