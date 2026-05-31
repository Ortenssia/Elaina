import { FreeChatCartridge } from "./FreeChatCartridge";
import { TrpgCartridge } from "./TrpgCartridge";
import { WerewolfCartridge } from "./WerewolfCartridge";
import type { GameCartridge } from "./GameCartridge";

export const CARTRIDGES: Record<string, GameCartridge> = {
  free_chat: FreeChatCartridge,
  trpg: TrpgCartridge,
  werewolf: WerewolfCartridge,
};

export function getCartridge(id: string): GameCartridge {
  return CARTRIDGES[id] || FreeChatCartridge;
}
