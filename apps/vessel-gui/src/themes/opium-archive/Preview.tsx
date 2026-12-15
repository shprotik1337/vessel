import "./preview.css";

/** Миниатюра главной. Рисуется и тогда, когда включена другая тема. */
export function OpiumArchivePreview() {
  return (
    <div className="oa-preview" aria-hidden="true">
      <i className="oa-preview-fog" />
      <i className="oa-preview-moon" />
      <i className="oa-preview-dom" />
      <i className="oa-preview-crow" />
      <i className="oa-preview-monk" />
      <i className="oa-preview-monk oa-preview-monk-right" />
      <span>Opium Archive</span>
    </div>
  );
}
