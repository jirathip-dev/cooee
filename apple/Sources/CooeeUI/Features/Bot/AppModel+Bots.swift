import CooeeFFI
import Foundation

extension AppModel {
    /// Opens the New bot sheet.
    func makeBot() async {
        guard let service = service as? BotService else { return }
        let generation = serviceGeneration
        do {
            let sheet = try await service.botSheet(id: nil)
            guard serviceGeneration == generation else { return }
            newBot = BotEditor(sheet: sheet, service: service) { [weak self] bot in
                guard let self, self.serviceGeneration == generation else { return }
                self.madeBot = PersonaCard(bot)
                self.feel(.picked)
                await self.refresh()
            }
        } catch {
            guard serviceGeneration == generation else { return }
            problem = error.localizedDescription
            feel(.failed)
        }
    }

    /// Starts a chat with the bot just made, once its sheet has gone.
    func openMadeBot() {
        guard let bot = madeBot else { return }
        madeBot = nil
        newChat = bot
    }

    /// Leaves what showed `bot`, which was removed. Its chat stays, with no bot to show a panel for.
    func removed(_ bot: String) async {
        if chat?.persona?.id == bot {
            showPanel = false
            chat?.persona = nil
        }
        forgetPanel(bot)
        await refresh()
    }
}
