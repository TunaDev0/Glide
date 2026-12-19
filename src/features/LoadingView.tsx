import { BrandMark } from "../components/Brand";
import { Spinner } from "../components/ui";
import { useI18n } from "../lib/i18n";

export function LoadingView() {
  const { t } = useI18n();
  return (
    <div className="view view--loading" role="status" aria-live="polite">
      <div className="loading-mark">
        <BrandMark size={40} />
      </div>
      <h1>{t("loading.title")}</h1>
      <p className="lede">{t("loading.lede")}</p>
      <Spinner size="md" />
    </div>
  );
}
