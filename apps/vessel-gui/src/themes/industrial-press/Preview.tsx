import "./preview.css";

/** Миниатюра первой полосы. Рисуется и тогда, когда включена другая тема. */
export function IndustrialPressPreview() {
  return (
    <div className="ip-preview" aria-hidden="true">
      <b>The Daily Edition</b>
      <div className="ip-preview-lead">
        <span>Today's frequency</span>
        <i />
      </div>
      <div className="ip-preview-chart">
        <em>1</em>
        <em>2</em>
        <em>3</em>
      </div>
      <div className="ip-preview-radio">
        <span>On air</span>
      </div>
    </div>
  );
}
