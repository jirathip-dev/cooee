// Mac notch island state machine & `@Observable` model (`docs/design/notch-island/README.md`):
// pure `IslandMachine` (hidden -> compact -> expanded), 5s glance polling while unlocked,
// lock handoff (`DELETE /island`) so iPhone Live Activity takes over, 300ms hover arming, and stale-request protection.
import CooeeFFI
import Foundation
import Observation

/// How far the Mac notch island is open.
public enum IslandPhase: Sendable, Equatable {
    case hidden
    case compact
    case expanded
}

/// Events moving the notch island state machine.
public enum IslandEvent: Sendable, Equatable {
    case work(Bool)
    case approvalPending
    case hoverIn
    case hoverOut
    case lock
    case unlock
}

/// Pure AppKit-free state machine for the Mac notch island (`docs/design/notch-island/README.md`).
public struct IslandMachine: Sendable, Equatable {
    public private(set) var phase = IslandPhase.hidden
    public private(set) var busy = false
    public private(set) var locked = false

    public init() {}

    public mutating func on(_ event: IslandEvent) {
        switch event {
        case .work(let now):
            busy = now
        case .approvalPending:
            busy = true
            if !locked { phase = .expanded }
        case .lock:
            locked = true
        case .unlock:
            locked = false
        case .hoverIn:
            if phase == .compact { phase = .expanded }
        case .hoverOut:
            if phase == .expanded { phase = .compact }
        }
        let shown = busy && !locked
        if !shown {
            phase = .hidden
        } else if phase == .hidden {
            phase = .compact
        }
    }
}

/// The expanded notch island's two tabs.
public enum IslandTab: String, CaseIterable, Sendable {
    case needs = "Needs you"
    case running = "Running"
}

/// `@Observable` Mac notch island coordinator backed by `SurfaceService` (Rust `CooeeClient`).
@MainActor @Observable
public final class NotchIslandModel {
    public static let pollInterval = Duration.seconds(5)
    public static let armingDelay = Duration.milliseconds(300)

    public private(set) var machine = IslandMachine()
    public private(set) var glance = CachedSnapshot()
    public private(set) var personas: [CachedPersona] = []
    public private(set) var armed = false
    public private(set) var answering: Set<UInt64> = []
    public var selectedTab: IslandTab?

    public var shownTab: IslandTab { selectedTab ?? (glance.asks.isEmpty ? .running : .needs) }
    public var busy: Bool { !glance.asks.isEmpty || !glance.running.isEmpty }

    @ObservationIgnored private let serviceProvider: @MainActor () -> SurfaceService?
    @ObservationIgnored private let armingDuration: Duration
    @ObservationIgnored private let pollDuration: Duration
    @ObservationIgnored private var pollTask: Task<Void, Never>?
    @ObservationIgnored private var armTask: Task<Void, Never>?
    @ObservationIgnored private var handoffTask: Task<Void, Never>?
    @ObservationIgnored private var seenAskItems: Set<UInt64> = []

    public init(
        serviceProvider: @escaping @MainActor () -> SurfaceService?,
        armingDelay: Duration = NotchIslandModel.armingDelay,
        pollInterval: Duration = NotchIslandModel.pollInterval
    ) {
        self.serviceProvider = serviceProvider
        self.armingDuration = armingDelay
        self.pollDuration = pollInterval
    }

    public func start() {
        guard pollTask == nil else { return }
        startPolling()
    }

    public func stop() {
        pollTask?.cancel()
        pollTask = nil
        armTask?.cancel()
        armTask = nil
        handoffTask?.cancel()
        handoffTask = nil
    }

    /// Updates personas used to resolve 3D bird species/colorways in island cards.
    public func updatePersonas(_ cards: [PersonaCard]) {
        personas = cards.map(CachedPersona.init)
    }

    /// Applies a fresh glance snapshot from `POST /island`; opens on Needs you when a new approval arrives.
    public func apply(_ snapshot: CachedSnapshot) {
        glance = snapshot
        let openItems = Set(snapshot.asks.compactMap { $0.request?.item })
        answering.formIntersection(openItems)
        let newlyPending = !openItems.subtracting(seenAskItems).isEmpty
        seenAskItems = openItems
        if newlyPending, !machine.locked {
            selectedTab = .needs
            settle(.approvalPending)
            scheduleArm()
        } else {
            settle(.work(busy))
        }
    }

    public func setHover(_ inside: Bool) {
        settle(inside ? .hoverIn : .hoverOut)
        if machine.phase == .expanded, !armed {
            scheduleArm()
        }
    }

    public func setLocked(_ locked: Bool) {
        settle(locked ? .lock : .unlock)
        if locked {
            pollTask?.cancel()
            pollTask = nil
            let service = serviceProvider()
            handoffTask?.cancel()
            handoffTask = Task { _ = try? await service?.island(present: false) }
        } else {
            startPolling()
        }
    }

    public func pick(_ tab: IslandTab) {
        selectedTab = tab
    }

    /// Answers a pending approval card bound strictly to `(thread, item, option)` so stale clicks are refused.
    public func answer(thread: String, item: UInt64, option: String) async {
        guard armed, !answering.contains(item), matchesOpenRequest(thread: thread, item: item, option: option) else {
            return
        }
        answering.insert(item)
        if let service = serviceProvider() {
            try? await service.answer(thread: thread, item: item, option: option, value: nil, passkey: nil)
        }
        answering.remove(item)
        glance.asks.removeAll { $0.thread == thread && $0.request?.item == item }
        seenAskItems.remove(item)
        settle(.work(busy))
    }

    public func open(_ thread: String) {
        SurfaceRouter.open(.thread(thread))
    }

    internal func waitForArming() async {
        await armTask?.value
    }

    internal func waitForLockHandoff() async {
        await handoffTask?.value
    }

    internal func matchesOpenRequest(thread: String, item: UInt64, option: String) -> Bool {
        glance.asks.contains { row in
            row.thread == thread && row.request?.item == item
                && row.request?.options.contains { $0.id == option } == true
        }
    }

    private func settle(_ event: IslandEvent) {
        machine.on(event)
        if machine.phase != .expanded {
            armed = false
            selectedTab = nil
            armTask?.cancel()
            armTask = nil
        }
    }

    private func scheduleArm() {
        armTask?.cancel()
        let delay = armingDuration
        armTask = Task { [weak self] in
            try? await Task.sleep(for: delay)
            guard !Task.isCancelled, let self else { return }
            self.armed = self.machine.phase == .expanded
        }
    }

    private func startPolling() {
        pollTask?.cancel()
        let interval = pollDuration
        pollTask = Task { [weak self] in
            while !Task.isCancelled {
                if let self, let service = self.serviceProvider() {
                    if let overview = try? await service.island(present: true) {
                        self.apply(CachedSnapshot(overview))
                    }
                }
                try? await Task.sleep(for: interval)
            }
        }
    }
}
