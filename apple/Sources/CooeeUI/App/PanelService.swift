import CooeeFFI

/// Every feature's calls. Each feature declares its own next to its screens; a new one is added to this list.
public typealias PanelService = BotService & MemoryService & SkillService & RoutineService & RulesService
    & SignInService & DeviceService & ConnectorService
