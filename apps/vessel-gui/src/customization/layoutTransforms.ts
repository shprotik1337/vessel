import type {
  BlockAlign,
  BlockCanvasPos,
  BlockWidth,
  CustomizationConfig,
} from "./types";

const DEFAULT_ROWS: string[][] = [["header"], ["wave"], ["playlists", "recent"], ["library"]];
const DEFAULT_ROWS_WITH_EMPTY: string[][] = [["header"], ["wave"], ["playlists", "recent"], ["library"], []];

export function applySetBlockWidth(
  prev: CustomizationConfig,
  id: string,
  width: BlockWidth,
): CustomizationConfig {
  return {
    ...prev,
    home: {
      ...prev.home,
      blockWidths: {
        ...prev.home.blockWidths,
        [id]: width,
      },
    },
  };
}

export function applySetBlockCanvasPos(
  prev: CustomizationConfig,
  id: string,
  pos: Partial<BlockCanvasPos>,
): CustomizationConfig {
  const current = prev.home.canvasPositions?.[id] || { x: 0, y: 0, w: "100%", widthPreset: "full" };
  return {
    ...prev,
    home: {
      ...prev.home,
      canvasPositions: {
        ...prev.home.canvasPositions,
        [id]: {
          ...current,
          ...pos,
        },
      },
    },
  };
}

export function applyToggleSectionLayoutMode(
  prev: CustomizationConfig,
  rowIndex: number,
): CustomizationConfig {
  const current = prev.home.freeLayoutSections || [];
  const isFree = current.includes(rowIndex);
  return {
    ...prev,
    home: {
      ...prev.home,
      freeLayoutSections: isFree ? current.filter((i) => i !== rowIndex) : [...current, rowIndex],
    },
  };
}

export function applyResetSectionOffsets(
  prev: CustomizationConfig,
  rowIndex: number,
): CustomizationConfig {
  const row = prev.home.rows?.[rowIndex] || [];
  const updatedCanvasPositions = { ...(prev.home.canvasPositions || {}) };
  for (const blockId of row) {
    if (updatedCanvasPositions[blockId]) {
      updatedCanvasPositions[blockId] = {
        ...updatedCanvasPositions[blockId],
        offsetX: 0,
        x: 0,
      };
    }
  }
  return {
    ...prev,
    home: {
      ...prev.home,
      canvasPositions: updatedCanvasPositions,
    },
  };
}

export function applyMoveBlock(
  prev: CustomizationConfig,
  id: string,
  direction: "up" | "down",
): CustomizationConfig {
  const order = [...prev.home.blockOrder];
  const idx = order.indexOf(id);
  if (idx === -1) return prev;
  const targetIdx = direction === "up" ? idx - 1 : idx + 1;
  if (targetIdx < 0 || targetIdx >= order.length) return prev;
  const temp = order[idx];
  order[idx] = order[targetIdx];
  order[targetIdx] = temp;
  return {
    ...prev,
    home: {
      ...prev.home,
      blockOrder: order,
    },
  };
}

export function applyReorderBlocks(
  prev: CustomizationConfig,
  sourceId: string,
  targetId: string,
): CustomizationConfig {
  const order = [...prev.home.blockOrder];
  const fromIdx = order.indexOf(sourceId);
  const toIdx = order.indexOf(targetId);
  if (fromIdx === -1 || toIdx === -1) return prev;
  order.splice(fromIdx, 1);
  order.splice(toIdx, 0, sourceId);
  return {
    ...prev,
    home: {
      ...prev.home,
      blockOrder: order,
    },
  };
}

export function applyToggleBlockVisibility(
  prev: CustomizationConfig,
  id: string,
): CustomizationConfig {
  const isHidden = prev.home.hiddenBlocks.includes(id);
  const hidden = isHidden
    ? prev.home.hiddenBlocks.filter((b) => b !== id)
    : [...prev.home.hiddenBlocks, id];
  return {
    ...prev,
    home: {
      ...prev.home,
      hiddenBlocks: hidden,
    },
  };
}

export function applyMoveBlockRow(
  prev: CustomizationConfig,
  id: string,
  direction: "up" | "down",
): CustomizationConfig {
  let rows = (prev.home.rows || DEFAULT_ROWS).map((r) => [...r]);
  const r = rows.findIndex((row) => row.includes(id));
  if (r === -1) return prev;

  if (direction === "up") {
    if (r === 0) return prev;
    if (rows[r].length > 1) {
      rows[r] = rows[r].filter((b) => b !== id);
      rows.splice(r, 0, [id]);
    } else {
      const temp = rows[r];
      rows[r] = rows[r - 1];
      rows[r - 1] = temp;
    }
  } else {
    if (rows[r].length > 1) {
      rows[r] = rows[r].filter((b) => b !== id);
      rows.splice(r + 1, 0, [id]);
    } else {
      if (r < rows.length - 1) {
        const temp = rows[r];
        rows[r] = rows[r + 1];
        rows[r + 1] = temp;
      } else {
        return prev;
      }
    }
  }

  rows = rows.filter((row) => row.length > 0);
  return {
    ...prev,
    home: {
      ...prev.home,
      rows,
      blockOrder: rows.flat(),
    },
  };
}

export function applyShiftBlockInRow(
  prev: CustomizationConfig,
  id: string,
  direction: "left" | "right",
): CustomizationConfig {
  const rows = (prev.home.rows || DEFAULT_ROWS).map((r) => [...r]);
  const r = rows.findIndex((row) => row.includes(id));
  if (r === -1) return prev;

  const currentRow = rows[r];
  if (currentRow.length > 1) {
    const idx = currentRow.indexOf(id);
    const targetIdx = direction === "left" ? idx - 1 : idx + 1;
    if (targetIdx >= 0 && targetIdx < currentRow.length) {
      const temp = currentRow[idx];
      currentRow[idx] = currentRow[targetIdx];
      currentRow[targetIdx] = temp;
      return {
        ...prev,
        home: {
          ...prev.home,
          rows,
          blockOrder: rows.flat(),
        },
      };
    }
    return prev;
  }

  const currentAlign = prev.home.blockAligns?.[id] || "left";
  const alignCycle: BlockAlign[] = ["left", "center", "right"];
  let curIdx = alignCycle.indexOf(currentAlign);
  if (curIdx === -1) curIdx = 0;
  let nextIdx = direction === "left" ? curIdx - 1 : curIdx + 1;
  if (nextIdx < 0) nextIdx = 0;
  if (nextIdx >= alignCycle.length) nextIdx = alignCycle.length - 1;

  return {
    ...prev,
    home: {
      ...prev.home,
      blockAligns: {
        ...prev.home.blockAligns,
        [id]: alignCycle[nextIdx],
      },
    },
  };
}

export function applySetBlockAlign(
  prev: CustomizationConfig,
  id: string,
  align: BlockAlign,
): CustomizationConfig {
  return {
    ...prev,
    home: {
      ...prev.home,
      blockAligns: {
        ...prev.home.blockAligns,
        [id]: align,
      },
    },
  };
}

export function applySeparateBlockToNewRow(
  prev: CustomizationConfig,
  id: string,
): CustomizationConfig {
  let rows = (prev.home.rows || DEFAULT_ROWS).map((r) => [...r]);
  const r = rows.findIndex((row) => row.includes(id));
  if (r === -1 || rows[r].length <= 1) return prev;
  rows[r] = rows[r].filter((b) => b !== id);
  rows.splice(r + 1, 0, [id]);
  rows = rows.filter((row) => row.length > 0);
  return {
    ...prev,
    home: {
      ...prev.home,
      rows,
      blockOrder: rows.flat(),
    },
  };
}

export function applyJoinBlockWithRowAbove(
  prev: CustomizationConfig,
  id: string,
): CustomizationConfig {
  let rows = (prev.home.rows || DEFAULT_ROWS).map((r) => [...r]);
  const r = rows.findIndex((row) => row.includes(id));
  if (r <= 0) return prev;
  rows[r] = rows[r].filter((b) => b !== id);
  rows[r - 1].push(id);
  rows = rows.filter((row) => row.length > 0);
  return {
    ...prev,
    home: {
      ...prev.home,
      rows,
      blockOrder: rows.flat(),
    },
  };
}

export function applyAddSection(prev: CustomizationConfig): CustomizationConfig {
  const currentRows = (prev.home.rows || DEFAULT_ROWS_WITH_EMPTY).map((r) => [...r]);
  return {
    ...prev,
    home: {
      ...prev.home,
      rows: [...currentRows, []],
    },
  };
}

export function applyRemoveSection(
  prev: CustomizationConfig,
  sectionIndex: number,
): CustomizationConfig {
  const currentRows = (prev.home.rows || DEFAULT_ROWS_WITH_EMPTY).map((r) => [...r]);
  if (sectionIndex < 0 || sectionIndex >= currentRows.length) return prev;

  const removedBlocks = currentRows[sectionIndex];
  currentRows.splice(sectionIndex, 1);

  if (removedBlocks.length > 0) {
    const targetIdx = Math.max(0, sectionIndex - 1);
    if (currentRows[targetIdx]) {
      currentRows[targetIdx].push(...removedBlocks);
    } else {
      currentRows.push(removedBlocks);
    }
  }

  if (currentRows.length === 0) {
    currentRows.push([]);
  }

  return {
    ...prev,
    home: {
      ...prev.home,
      rows: currentRows,
      blockOrder: currentRows.flat(),
    },
  };
}

export function applyMovePanel(
  prev: CustomizationConfig,
  panelId: string,
  targetSectionIndex: number,
  targetSlotIndex?: number,
): CustomizationConfig {
  let currentRows = (prev.home.rows || DEFAULT_ROWS_WITH_EMPTY).map((r) => [...r]);

  while (currentRows.length <= targetSectionIndex) {
    currentRows.push([]);
  }

  const sourceRowIndex = currentRows.findIndex((r) => r.includes(panelId));
  let sourceSlotIndex = -1;
  if (sourceRowIndex >= 0) {
    sourceSlotIndex = currentRows[sourceRowIndex].indexOf(panelId);
  }

  if (sourceRowIndex === targetSectionIndex && sourceSlotIndex >= 0 && typeof targetSlotIndex === "number") {
    const row = [...currentRows[targetSectionIndex]];
    row.splice(sourceSlotIndex, 1);
    let adjustedTarget = targetSlotIndex;
    if (sourceSlotIndex < targetSlotIndex) {
      adjustedTarget = targetSlotIndex - 1;
    }
    if (adjustedTarget < 0) adjustedTarget = 0;
    if (adjustedTarget > row.length) adjustedTarget = row.length;
    row.splice(adjustedTarget, 0, panelId);
    currentRows[targetSectionIndex] = row;
  } else {
    currentRows = currentRows.map((r) => r.filter((id) => id !== panelId));
    const targetRow = currentRows[targetSectionIndex] || [];
    if (typeof targetSlotIndex === "number" && targetSlotIndex >= 0 && targetSlotIndex <= targetRow.length) {
      targetRow.splice(targetSlotIndex, 0, panelId);
    } else {
      targetRow.push(panelId);
    }
    currentRows[targetSectionIndex] = targetRow;
  }

  const hidden = (prev.home.hiddenBlocks || []).filter((b) => b !== panelId);
  const order = currentRows.flat();
  const updatedBlockWidths = { ...(prev.home.blockWidths || {}) };

  // If the target section now has multiple blocks, make sure they don't force each other to wrap onto separate lines
  if (currentRows[targetSectionIndex].length > 1) {
    for (const bid of currentRows[targetSectionIndex]) {
      if (!updatedBlockWidths[bid] || updatedBlockWidths[bid] === "full") {
        updatedBlockWidths[bid] = "half";
      }
    }
  }

  return {
    ...prev,
    home: {
      ...prev.home,
      rows: currentRows,
      blockOrder: order,
      hiddenBlocks: hidden,
      blockWidths: updatedBlockWidths,
    },
  };
}

export function applyDeleteBlock(prev: CustomizationConfig, id: string): CustomizationConfig {
  const rows = (prev.home.rows || []).map((r) => r.filter((b) => b !== id));
  return {
    ...prev,
    home: {
      ...prev.home,
      blockOrder: prev.home.blockOrder.filter((b) => b !== id),
      rows,
    },
  };
}

export function applyAddBlock(
  prev: CustomizationConfig,
  id: string,
  targetSectionIndex?: number,
): CustomizationConfig {
  let rows = (prev.home.rows || DEFAULT_ROWS_WITH_EMPTY).map((r) => [...r]);
  rows = rows.map((r) => r.filter((b) => b !== id));

  if (typeof targetSectionIndex === "number" && targetSectionIndex >= 0 && targetSectionIndex < rows.length) {
    rows[targetSectionIndex].push(id);
  } else {
    const emptyIdx = rows.findIndex((r) => r.length === 0);
    if (emptyIdx !== -1) {
      rows[emptyIdx].push(id);
    } else {
      rows.push([id]);
    }
  }

  const order = rows.flat();
  const hidden = (prev.home.hiddenBlocks || []).filter((b) => b !== id);

  return {
    ...prev,
    home: {
      ...prev.home,
      blockOrder: order,
      hiddenBlocks: hidden,
      rows,
    },
  };
}

export function applySetBlockGridColumns(
  prev: CustomizationConfig,
  id: string,
  cols: number,
): CustomizationConfig {
  return {
    ...prev,
    home: {
      ...prev.home,
      gridColumns: {
        ...prev.home.gridColumns,
        [id]: cols,
      },
    },
  };
}
