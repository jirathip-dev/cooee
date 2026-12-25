import CooeeFFI

/// Every feature's calls. Each feature declares its own next to its screens; a new one is added to this list.
public typealias PanelService = BotService
    & ConnectorService
    & DeviceService
    & MemoryService
    & RoutineService
    & RulesService
    & SignInService
    & SkillService
