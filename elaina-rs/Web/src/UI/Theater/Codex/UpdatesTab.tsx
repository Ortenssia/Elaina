import type {
  TheaterAssetSubscription,
  TheaterCharacterCard,
  TheaterPreset,
  TheaterWorldbook,
} from "../../../Service/theaterApi";
import { TheaterUpdatesPanel } from "../TheaterUpdatesPanel";

export interface UpdatesTabProps {
  cards: TheaterCharacterCard[];
  worldbooks: TheaterWorldbook[];
  presets: TheaterPreset[];
  subscriptions: TheaterAssetSubscription[];
  onRefreshState: () => Promise<void>;
  onNotice: (msg: string | null) => void;
}

export default function UpdatesTab({
  cards,
  worldbooks,
  presets,
  subscriptions,
  onRefreshState,
  onNotice,
}: UpdatesTabProps) {
  return (
    <TheaterUpdatesPanel
      cards={cards}
      worldbooks={worldbooks}
      presets={presets}
      subscriptions={subscriptions}
      onRefreshState={onRefreshState}
      onNotice={onNotice}
    />
  );
}
