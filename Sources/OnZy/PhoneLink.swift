import AppKit
import CoreImage.CIFilterBuiltins
import Network
import OnZyCore
import SwiftUI

/// Control from a phone: a page served on the local network to paired phones. Off until the person turns it on.
@MainActor final class PhoneLink: ObservableObject {
    @Published private(set) var access: PhoneAccess
    @Published private(set) var address: String?
    @Published private(set) var problem: String?
    @Published var shown = false
    weak var model: AppModel?
    private let file: URL
    private var server: PhoneServer?
    private var starting: Task<Void, Never>?
    private let network = NWPathMonitor()
    static let port: UInt16 = 47303
    static let cookie = "onzy03"

    init(_ file: URL) { self.file = file; access = PhoneAccess.load(file) }

    func begin() {
        network.pathUpdateHandler = { [weak self] _ in Task { @MainActor in self?.follow() } }
        network.start(queue: .main)
    }
    /// Another Wi-Fi means another address.
    private func follow() {
        guard access.enabled, starting == nil else { return }
        if PhoneServer.localAddress() != address || server == nil { restart() }
    }
    func setEnabled(_ on: Bool) {
        access.enabled = on; save()
        if on { restart() } else { access.dropCode(); stop() }
    }
    func newCode() { access.newCode() }
    func dropCode() { access.dropCode() }
    func remove(_ id: UUID) { access.remove(id); save() }
    private func save() {
        do { try access.save(file) } catch { problem = error.localizedDescription }
    }
    private func stop() { starting?.cancel(); starting = nil; server?.stop(); server = nil; address = nil; problem = nil }
    private func restart() {
        stop()
        guard let host = PhoneServer.localAddress() else { problem = "Mac není připojený k místní síti."; return }
        let server = PhoneServer { [weak self] request in await self?.respond(request) ?? .init("503 Service Unavailable") }
        starting = Task {
            do {
                try await server.start(host: host, port: Self.port)
                guard !Task.isCancelled, access.enabled else { server.stop(); return }
                self.server = server; address = host
            } catch {
                if Task.isCancelled { return }
                problem = "Připojení pro telefon se nespustilo. " + error.localizedDescription
            }
            starting = nil
        }
    }
    /// The code sits behind #, so the phone never sends it as part of an address.
    var link: String? {
        guard let address, let code = access.code else { return nil }
        return "http://\(address):\(Self.port)/#\(code.text)"
    }

    // MARK: Answers

    private func json(_ object: [String: Any], _ status: String = "200 OK") -> PhoneServer.Reply {
        .init(status, body: (try? JSONSerialization.data(withJSONObject: object)) ?? Data())
    }
    private static let logo = Bundle.main.url(forResource: "OnZy-logo", withExtension: "png").flatMap { try? Data(contentsOf: $0) }

    func respond(_ request: PhoneServer.Request, host: String? = nil) async -> PhoneServer.Reply {
        // A web page elsewhere could point its own name at this address; only the address itself is served.
        guard let expected = host ?? address, request.headers["host"] == "\(expected):\(Self.port)" else { return .init("403 Forbidden") }
        if request.method == "GET" {
            switch request.path {
            case "/": return .init(type: "text/html; charset=utf-8", body: Data(PhonePage.html.utf8))
            case "/logo.png": return Self.logo.map { .init(type: "image/png", body: $0) } ?? .init("404 Not Found")
            default: break
            }
        }
        // Other sites cannot add this header without permission, which is never given.
        guard request.headers["x-onzy"] == "1" else { return .init("403 Forbidden") }
        if request.method == "POST", request.path == "/pair" {
            let agent = request.headers["user-agent"] ?? ""
            let name = agent.contains("iPhone") ? "iPhone" : agent.contains("iPad") ? "iPad" : agent.contains("Android") ? "Android" : "Prohlížeč"
            guard let key = access.pair(request.json["code"] as? String ?? "", name: name) else {
                return json(["error": "Kód už neplatí. V OnZy na Macu vytvořte nový."], "403 Forbidden")
            }
            save()
            var reply = json(["ok": true])
            reply.cookie = "\(Self.cookie)=\(key); Path=/; Max-Age=31536000; HttpOnly; SameSite=Strict"
            return reply
        }
        guard access.device(request.cookie(Self.cookie)) != nil else { return json(["error": "Telefon není spárovaný."], "401 Unauthorized") }
        guard let model else { return .init("503 Service Unavailable") }
        switch (request.method, request.path) {
        case ("GET", "/state"): return json(model.phoneState(request.query["thread"].flatMap(UUID.init)))
        case ("POST", "/send"):
            let thread = (request.json["thread"] as? String).flatMap(UUID.init)
            switch model.phoneSend(request.json["text"] as? String ?? "", thread: thread) {
            case .success(let id): return json(["thread": id.uuidString])
            case .failure(let error): return json(["error": error.localizedDescription], "409 Conflict")
            }
        case ("POST", "/stop"):
            // Only the task the phone was showing, not one that started meanwhile.
            guard let id = (request.json["run"] as? String).flatMap(UUID.init), model.activeRun?.id == id else { return json(["error": "Úkol už neběží."], "409 Conflict") }
            model.cancel()
            return json(["ok": true])
        default: return .init("404 Not Found")
        }
    }
}

extension AppModel {
    func phoneState(_ thread: UUID?) -> [String: Any] {
        let names: [Run.State: String] = [.running: "running", .done: "done", .failed: "failed", .cancelled: "cancelled"]
        var state: [String: Any] = [
            "threads": threads.prefix(40).map { ["id": $0.id.uuidString, "title": $0.title, "running": $0.isRunning] as [String: Any] },
            "model": usesAgent ? writer.map { $0.label } ?? provider.name : settings.effort == .free ? "Free" : provider.name,
        ]
        if let reason = phoneObstacle(thread) { state["obstacle"] = reason }
        if let thread, let open = threads.first(where: { $0.id == thread }) {
            state["title"] = open.title
            state["runs"] = open.runs.suffix(20).map { run -> [String: Any] in
                ["id": run.id.uuidString, "task": run.task, "state": names[run.state] ?? "", "result": String(run.result.prefix(60_000)), "error": run.error ?? "",
                 "changes": run.changes?.count ?? 0,
                 "steps": run.steps.map { ["title": $0.title, "state": $0.state.rawValue, "model": $0.model?.label ?? ""] }]
            }
        }
        return state
    }

    /// Why the phone cannot send right now.
    func phoneObstacle(_ thread: UUID?) -> String? {
        if developing { return "Na Macu je zapnutý vývojářský mod. Z telefonu se OnZy měnit nedá." }
        if activeRun != nil || developmentBusy { return "Na Macu už běží úkol." }
        for folder in (threads.first(where: { $0.id == thread })?.runs.last?.folders ?? []).map({ $0.resolvingSymlinksInPath().path }) {
            let own = project.root.path
            if (folder + "/").hasPrefix(own + "/") || (own + "/").hasPrefix(folder + "/") { return "Tato konverzace upravuje samotné OnZy. Pokračujte na Macu." }
        }
        return nil
    }

    func phoneSend(_ text: String, thread: UUID?) -> Result<UUID, ProviderError> {
        let text = text.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !text.isEmpty else { return .failure(ProviderError("Napište zadání.")) }
        guard text.count <= 20_000 else { return .failure(ProviderError("Zadání je příliš dlouhé.")) }
        if let reason = phoneObstacle(thread) { return .failure(ProviderError(reason)) }
        if let thread, !threads.contains(where: { $0.id == thread }) { return .failure(ProviderError("Konverzace už neexistuje.")) }
        let before = (selection, attached, skill, useBrowser, newFolder)
        func back() { selection = before.0; useBrowser = before.3; attached = before.1; skill = before.2; newFolder = before.4 }
        selection = thread
        useBrowser = false
        if thread == nil { folder = nil; skill = nil } else if skill?.isInterview != true { skill = nil }
        guard canAnswer else { back(); return .failure(ProviderError("Vybraný model teď není dostupný. Na Macu vyberte jiný.")) }
        let known = runs.first?.id, earlier = problem
        start(text, phone: true)
        guard let run = runs.first, run.id != known else {
            let reason = problem ?? "Úkol se nepodařilo spustit."
            problem = earlier; back()
            return .failure(ProviderError(reason))
        }
        return .success(run.threadID)
    }
}

// MARK: Window

struct PhoneButton: View {
    @ObservedObject var model: AppModel
    @ObservedObject var phone: PhoneLink
    var body: some View {
        Button { phone.shown.toggle() } label: { Label("Telefon", systemImage: phone.access.enabled ? "iphone.radiowaves.left.and.right" : "iphone") }
            .help(phone.access.enabled ? "Ovládání z telefonu je zapnuté" : "Ovládání z telefonu")
            .popover(isPresented: $phone.shown, arrowEdge: .bottom) { PhonePanel(model: model, phone: phone).frame(width: 300) }
    }
}

struct PhonePanel: View {
    @ObservedObject var model: AppModel
    @ObservedObject var phone: PhoneLink
    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            Toggle("Ovládání z telefonu", isOn: Binding(get: { phone.access.enabled }, set: { phone.setEnabled($0); if $0 { phone.newCode() } })).toggleStyle(.switch).font(.headline)
            if phone.access.enabled {
                if let problem = phone.problem { Text(problem).foregroundStyle(.orange) }
                TimelineView(.periodic(from: .now, by: 5)) { tick in
                    if let link = phone.link, let code = phone.access.code, code.expires > tick.date {
                        VStack(spacing: 8) {
                            QRCode(text: link).frame(width: 200, height: 200).accessibilityLabel("QR kód pro spárování telefonu")
                            Text("Naskenujte fotoaparátem telefonu na stejné Wi-Fi. Kód platí 5 minut a jen jednou.")
                                .font(.callout).foregroundStyle(.secondary).multilineTextAlignment(.center)
                        }.frame(maxWidth: .infinity)
                    } else if phone.address != nil {
                        Button(phone.access.devices.isEmpty ? "Zobrazit QR kód" : "Spárovat další telefon", systemImage: "qrcode") { phone.newCode() }
                    } else if phone.problem == nil { ProgressView().controlSize(.small) }
                }
                ForEach(phone.access.devices) { device in
                    HStack {
                        Label(device.name, systemImage: device.name == "Prohlížeč" ? "globe" : "iphone")
                        Text(device.paired.formatted(date: .numeric, time: .shortened)).font(.caption).foregroundStyle(.secondary)
                        Spacer()
                        Button("Odpojit") { phone.remove(device.id) }.controlSize(.small)
                    }
                }
                Toggle("Nevypínat Mac", isOn: $model.keepAwake).help("Uspaný Mac telefon nenajde")
            }
            Text("Funguje jen v místní síti, dokud OnZy běží. Spojení není šifrované, na cizí Wi-Fi ho vypněte. Vývojářský mod, přístup k celému počítači ani akce, které se potvrzují, z telefonu nejdou.")
                .font(.caption).foregroundStyle(.secondary)
        }
        .fixedSize(horizontal: false, vertical: true).padding(16)
        .onDisappear { phone.dropCode() }
    }
}

struct QRCode: View {
    let text: String
    var body: some View {
        if let image = Self.image(text) {
            Image(nsImage: image).interpolation(.none).resizable().scaledToFit().padding(10).background(.white, in: RoundedRectangle(cornerRadius: 12))
        }
    }
    static func image(_ text: String) -> NSImage? {
        let filter = CIFilter.qrCodeGenerator()
        filter.message = Data(text.utf8); filter.correctionLevel = "M"
        guard let output = filter.outputImage, let image = CIContext().createCGImage(output, from: output.extent) else { return nil }
        return NSImage(cgImage: image, size: output.extent.size)
    }
}
