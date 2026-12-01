import React from "react";

export const Clothespin: React.FC<{ pinned: boolean }> = ({ pinned }) => {
  const bodyColor = pinned ? "#64748b" : "#eab308";
  const darkShade = pinned ? "#475569" : "#ca8a04";
  const springColor = pinned ? "#cbd5e1" : "#94a3b8";

  return (
    <svg
      className="clothespin"
      width="18"
      height="28"
      viewBox="0 0 18 28"
      fill="none"
      xmlns="http://www.w3.org/2000/svg"
    >
      <rect x="4" y="1" width="10" height="25" rx="3" fill={bodyColor} />
      <rect x="4" y="1" width="4" height="25" rx="2" fill={darkShade} opacity="0.35" />
      <rect x="3" y="10" width="12" height="3" rx="1.2" fill={springColor} />
      <circle cx="9" cy="11.5" r="1.3" fill="#1e293b" />
    </svg>
  );
};
