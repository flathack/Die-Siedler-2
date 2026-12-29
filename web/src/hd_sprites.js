// Hochaufloesender 2x-Supersampling HD-Sprite-Atlas fuer alle 4 Voelker, 32 Gebaeude,
// 3 Baustufen, Natur (Baeume/Felsen/Weizen), 31 Waren, animierte Siedler, Esel,
// Wildtiere, Geologenschilder, 1v1-Schwertduelle, Katapultgeschosse & Schiffe (Issues #34 & #35).
// 100% eigene, prozedural vorgerenderte HD-Grafik — keine Original-Assets!

const buildingCache = new Map();
const treeCache = new Map();
const stoneCache = new Map();

function factionStyle(faction) {
  switch (faction) {
    case "vikings":
      return {
        faction: "vikings",
        wallFront: "#7f5c3a",
        wallSide: "#5c4026",
        wallTrim: "#3d2815",
        roofMain: "#4d433a",
        roofLight: "#6a5c4f",
        roofDark: "#322b25",
        accent: "#c49a52",
        roofPitch: 1.38, // Steiles nordisches Schindeldach
        dome: false,
        pagoda: false,
      };
    case "nubians":
      return {
        faction: "nubians",
        wallFront: "#dfc18d",
        wallSide: "#b8955c",
        wallTrim: "#7c5f34",
        roofMain: "#c98b3e",
        roofLight: "#e3ab5d",
        roofDark: "#8f5e24",
        accent: "#2d8c94",
        roofPitch: 0.72, // Flache Lehm-/Sandsteindaecher & Kuppeln
        dome: true,
        pagoda: false,
      };
    case "japanese":
      return {
        faction: "japanese",
        wallFront: "#ebe4d2",
        wallSide: "#c9bfa8",
        wallTrim: "#3b2c20",
        roofMain: "#2b5663",
        roofLight: "#3f7687",
        roofDark: "#1a3740",
        accent: "#c23b2b",
        roofPitch: 1.05, // Geschwungene Pagodendaecher
        dome: false,
        pagoda: true,
      };
    case "romans":
    default:
      return {
        faction: "romans",
        wallFront: "#e5d5b8",
        wallSide: "#bfae8e",
        wallTrim: "#63533d",
        roofMain: "#b5462d",
        roofLight: "#d15e42",
        roofDark: "#7d2c1b",
        accent: "#d9b35b",
        roofPitch: 0.95, // Roemische Terrakotta-Ziegel & Saeulen
        dome: false,
        pagoda: false,
      };
  }
}

function buildingSizeTier(kind) {
  if (
    [
      "headquarters",
      "farm",
      "pig_farm",
      "fortress",
      "harbor",
      "storehouse",
      "donkey_breeder",
    ].includes(kind)
  ) {
    return "castle";
  }
  if (
    [
      "sawmill",
      "mill",
      "bakery",
      "slaughterhouse",
      "brewery",
      "iron_smelter",
      "armory",
      "metalworks",
      "mint",
      "shipyard",
      "watchtower",
      "catapult",
    ].includes(kind)
  ) {
    return "house";
  }
  if (kind.endsWith("_mine")) {
    return "mine";
  }
  return "hut";
}

function drawMullionWindow(ctx, x, y, w, h, lit = true) {
  ctx.save();
  // Sanfter Lichtschein um beleuchtete Sprossenfenster (#53)
  if (lit) {
    ctx.fillStyle = "rgba(255, 210, 110, 0.22)";
    ctx.fillRect(x - 1.5, y - 1.5, w + 3, h + 3);
  }
  ctx.fillStyle = lit ? "#ffdf85" : "#2e241b";
  ctx.fillRect(x, y, w, h);
  ctx.strokeStyle = "#3a2514";
  ctx.lineWidth = 1.1;
  ctx.strokeRect(x, y, w, h);
  // Sprossenkreuz
  ctx.beginPath();
  ctx.moveTo(x + w * 0.5, y);
  ctx.lineTo(x + w * 0.5, y + h);
  ctx.moveTo(x, y + h * 0.5);
  ctx.lineTo(x + w, y + h * 0.5);
  ctx.stroke();
  ctx.restore();
}

function drawIsoBox(ctx, cx, by, w, d, h, frontCol, sideCol, topCol, strokeCol, wallKind = "masonry") {
  const hw = w * 0.5;
  const hd = d * 0.5;

  // Linke/vordere Wand mit Mauerwerk-/Fachwerk-Textur & Ambient Occlusion (#53)
  ctx.save();
  ctx.beginPath();
  ctx.moveTo(cx - hw, by - hd);
  ctx.lineTo(cx, by);
  ctx.lineTo(cx, by - h);
  ctx.lineTo(cx - hw, by - hd - h);
  ctx.closePath();
  ctx.fillStyle = frontCol;
  ctx.fill();
  ctx.clip();

  // Boden-Ambient-Occlusion + Dachueberstand-Schatten
  const aoBot = ctx.createLinearGradient(0, by - h, 0, by);
  aoBot.addColorStop(0, "rgba(0, 0, 0, 0.22)");
  aoBot.addColorStop(0.22, "rgba(0, 0, 0, 0.0)");
  aoBot.addColorStop(0.76, "rgba(0, 0, 0, 0.0)");
  aoBot.addColorStop(1, "rgba(0, 0, 0, 0.28)");
  ctx.fillStyle = aoBot;
  ctx.fillRect(cx - hw, by - hd - h, hw, h + hd);

  // Texturierte Mauer-/Fachwerk-Fugen
  ctx.strokeStyle = wallKind === "timber" ? "rgba(48, 28, 12, 0.55)" : "rgba(42, 32, 22, 0.26)";
  ctx.lineWidth = wallKind === "timber" ? 1.4 : 0.85;
  const rows = Math.max(2, Math.floor(h / 5));
  for (let r = 1; r < rows; r++) {
    const ry = by - (r / rows) * h;
    ctx.beginPath();
    ctx.moveTo(cx - hw, ry - hd);
    ctx.lineTo(cx, ry);
    ctx.stroke();
  }
  if (wallKind === "timber") {
    // Fachwerk-Stuetzen & Andreaskreuz
    ctx.beginPath();
    ctx.moveTo(cx - hw * 0.5, by - hd * 0.5);
    ctx.lineTo(cx - hw * 0.5, by - hd * 0.5 - h);
    ctx.moveTo(cx - hw, by - hd);
    ctx.lineTo(cx, by - h);
    ctx.stroke();
  } else {
    // Versetzte Mauerstein-Stoesse
    for (let r = 0; r < rows; r++) {
      const t0 = r / rows;
      const t1 = (r + 1) / rows;
      const shift = (r % 2) * 0.22;
      for (let c = 0.2 + shift; c < 0.95; c += 0.34) {
        const bx = cx - hw * (1 - c);
        const baseOff = hd * (1 - c);
        ctx.beginPath();
        ctx.moveTo(bx, by - baseOff - t0 * h);
        ctx.lineTo(bx, by - baseOff - t1 * h);
        ctx.stroke();
      }
    }
  }
  ctx.restore();

  ctx.strokeStyle = strokeCol;
  ctx.lineWidth = 1.4;
  ctx.beginPath();
  ctx.moveTo(cx - hw, by - hd);
  ctx.lineTo(cx, by);
  ctx.lineTo(cx, by - h);
  ctx.lineTo(cx - hw, by - hd - h);
  ctx.closePath();
  ctx.stroke();

  // Rechte Schattenwand mit Textur & Ambient Occlusion
  ctx.save();
  ctx.beginPath();
  ctx.moveTo(cx, by);
  ctx.lineTo(cx + hw, by - hd);
  ctx.lineTo(cx + hw, by - hd - h);
  ctx.lineTo(cx, by - h);
  ctx.closePath();
  ctx.fillStyle = sideCol;
  ctx.fill();
  ctx.clip();

  const aoSide = ctx.createLinearGradient(0, by - h, 0, by);
  aoSide.addColorStop(0, "rgba(0, 0, 0, 0.28)");
  aoSide.addColorStop(0.24, "rgba(0, 0, 0, 0.0)");
  aoSide.addColorStop(0.75, "rgba(0, 0, 0, 0.0)");
  aoSide.addColorStop(1, "rgba(0, 0, 0, 0.32)");
  ctx.fillStyle = aoSide;
  ctx.fillRect(cx, by - hd - h, hw, h + hd);

  ctx.strokeStyle = wallKind === "timber" ? "rgba(38, 22, 10, 0.55)" : "rgba(25, 19, 14, 0.28)";
  ctx.lineWidth = wallKind === "timber" ? 1.3 : 0.8;
  for (let r = 1; r < rows; r++) {
    const ry = by - (r / rows) * h;
    ctx.beginPath();
    ctx.moveTo(cx, ry);
    ctx.lineTo(cx + hw, ry - hd);
    ctx.stroke();
  }
  ctx.restore();

  ctx.strokeStyle = strokeCol;
  ctx.lineWidth = 1.4;
  ctx.beginPath();
  ctx.moveTo(cx, by);
  ctx.lineTo(cx + hw, by - hd);
  ctx.lineTo(cx + hw, by - hd - h);
  ctx.lineTo(cx, by - h);
  ctx.closePath();
  ctx.stroke();

  // Beleuchtetes Sprossenfenster auf groesseren Seitenwaenden (#53)
  if (w >= 34 && h >= 15) {
    drawMullionWindow(ctx, cx + hw * 0.26, by - hd * 0.35 - h * 0.62, Math.min(7, w * 0.16), Math.min(7, h * 0.34), true);
  }

  if (topCol) {
    ctx.fillStyle = topCol;
    ctx.beginPath();
    ctx.moveTo(cx, by - h - d);
    ctx.lineTo(cx + hw, by - hd - h);
    ctx.lineTo(cx, by - h);
    ctx.lineTo(cx - hw, by - hd - h);
    ctx.closePath();
    ctx.fill();
    ctx.stroke();
  }
}

function drawFactionRoof(ctx, cx, baseY, w, d, style, heightMul = 1.0) {
  const hw = w * 0.56;
  const hd = d * 0.56;
  const rh = 18 * style.roofPitch * heightMul;

  ctx.strokeStyle = style.roofDark;
  ctx.lineWidth = 1.5;

  if (style.dome) {
    // Nubische Kuppel + flaches Zinnen-Gesims & Rippen
    ctx.fillStyle = style.roofMain;
    ctx.beginPath();
    ctx.moveTo(cx, baseY - d);
    ctx.lineTo(cx + hw, baseY - hd);
    ctx.lineTo(cx, baseY);
    ctx.lineTo(cx - hw, baseY - hd);
    ctx.closePath();
    ctx.fill();
    ctx.stroke();

    const grad = ctx.createRadialGradient(cx - 5, baseY - hd - rh * 0.65, 2, cx, baseY - hd, hw * 0.72);
    grad.addColorStop(0, style.roofLight);
    grad.addColorStop(1, style.roofDark);
    ctx.fillStyle = grad;
    ctx.beginPath();
    ctx.ellipse(cx, baseY - hd - 2, hw * 0.62, rh * 0.78, 0, Math.PI, 0);
    ctx.closePath();
    ctx.fill();
    ctx.stroke();

    // Feine Kuppel-Segmentlinien + goldene Spitze
    ctx.strokeStyle = "rgba(75, 45, 16, 0.35)";
    ctx.lineWidth = 0.9;
    ctx.beginPath();
    ctx.ellipse(cx, baseY - hd - 2, hw * 0.28, rh * 0.76, 0, Math.PI, 0);
    ctx.stroke();
    ctx.fillStyle = style.accent;
    ctx.beginPath();
    ctx.arc(cx, baseY - hd - rh * 0.8 - 2, 2.2, 0, Math.PI * 2);
    ctx.fill();
    return;
  }

  if (style.pagoda) {
    // Geschwungenes japanisches Pagodendach mit Ziegelrippen & hochgezogenen Ecken
    ctx.fillStyle = style.roofLight;
    ctx.beginPath();
    ctx.moveTo(cx - hw * 1.15, baseY - hd + 2);
    ctx.quadraticCurveTo(cx - hw * 0.4, baseY - hd - rh * 0.4, cx, baseY - hd - rh);
    ctx.lineTo(cx, baseY + 1);
    ctx.quadraticCurveTo(cx - hw * 0.6, baseY - 2, cx - hw * 1.15, baseY - hd + 2);
    ctx.closePath();
    ctx.fill();
    ctx.stroke();

    ctx.fillStyle = style.roofMain;
    ctx.beginPath();
    ctx.moveTo(cx + hw * 1.15, baseY - hd + 2);
    ctx.quadraticCurveTo(cx + hw * 0.4, baseY - hd - rh * 0.4, cx, baseY - hd - rh);
    ctx.lineTo(cx, baseY + 1);
    ctx.quadraticCurveTo(cx + hw * 0.6, baseY - 2, cx + hw * 1.15, baseY - hd + 2);
    ctx.closePath();
    ctx.fill();
    ctx.stroke();

    // Ziegelrippen-Linien
    ctx.strokeStyle = "rgba(18, 36, 44, 0.4)";
    ctx.lineWidth = 0.85;
    for (let i = 1; i <= 3; i++) {
      const f = i / 4;
      ctx.beginPath();
      ctx.moveTo(cx - hw * 1.05 * f, baseY - hd * f - rh * (1 - f) * 0.85);
      ctx.lineTo(cx, baseY - hd * f - rh * (1 - f) + 3);
      ctx.lineTo(cx + hw * 1.05 * f, baseY - hd * f - rh * (1 - f) * 0.85);
      ctx.stroke();
    }

    ctx.strokeStyle = style.accent;
    ctx.lineWidth = 2;
    ctx.beginPath();
    ctx.moveTo(cx - 5, baseY - hd - rh);
    ctx.lineTo(cx + 5, baseY - hd - rh);
    ctx.stroke();
    return;
  }

  // Klassisches roemisches / Wikinger Satteldach mit Dachziegel-/Schindelreihen (#53)
  ctx.save();
  ctx.fillStyle = style.roofLight;
  ctx.beginPath();
  ctx.moveTo(cx - hw, baseY - hd + 2);
  ctx.lineTo(cx, baseY - hd - rh);
  ctx.lineTo(cx, baseY + 2);
  ctx.closePath();
  ctx.fill();
  ctx.clip();

  ctx.strokeStyle = "rgba(55, 22, 12, 0.34)";
  ctx.lineWidth = 0.9;
  const tileRows = 4;
  for (let r = 1; r <= tileRows; r++) {
    const f = r / (tileRows + 1);
    const yL = baseY - hd - rh + (rh + 2) * f;
    const yR = baseY - hd - rh + (rh + hd + 2) * f;
    ctx.beginPath();
    ctx.moveTo(cx - hw, yL);
    ctx.lineTo(cx, yR);
    ctx.stroke();
  }
  ctx.restore();

  ctx.strokeStyle = style.roofDark;
  ctx.lineWidth = 1.4;
  ctx.beginPath();
  ctx.moveTo(cx - hw, baseY - hd + 2);
  ctx.lineTo(cx, baseY - hd - rh);
  ctx.lineTo(cx, baseY + 2);
  ctx.closePath();
  ctx.stroke();

  ctx.save();
  ctx.fillStyle = style.roofMain;
  ctx.beginPath();
  ctx.moveTo(cx + hw, baseY - hd + 2);
  ctx.lineTo(cx, baseY - hd - rh);
  ctx.lineTo(cx, baseY + 2);
  ctx.closePath();
  ctx.fill();
  ctx.clip();

  ctx.strokeStyle = "rgba(35, 16, 10, 0.38)";
  ctx.lineWidth = 0.9;
  for (let r = 1; r <= tileRows; r++) {
    const f = r / (tileRows + 1);
    const yL = baseY - hd - rh + (rh + hd + 2) * f;
    const yR = baseY - hd - rh + (rh + 2) * f;
    ctx.beginPath();
    ctx.moveTo(cx, yL);
    ctx.lineTo(cx + hw, yR);
    ctx.stroke();
  }
  ctx.restore();

  ctx.strokeStyle = style.roofDark;
  ctx.lineWidth = 1.4;
  ctx.beginPath();
  ctx.moveTo(cx + hw, baseY - hd + 2);
  ctx.lineTo(cx, baseY - hd - rh);
  ctx.lineTo(cx, baseY + 2);
  ctx.closePath();
  ctx.stroke();

  // Firstkante-Highlight
  ctx.strokeStyle = "rgba(255, 240, 210, 0.38)";
  ctx.lineWidth = 1.1;
  ctx.beginPath();
  ctx.moveTo(cx, baseY - hd - rh);
  ctx.lineTo(cx, baseY + 1);
  ctx.stroke();

  // Wikinger-Giebelhoerner
  if (style.roofPitch > 1.2) {
    ctx.strokeStyle = style.accent;
    ctx.lineWidth = 2;
    ctx.beginPath();
    ctx.moveTo(cx - 4, baseY - hd - rh - 5);
    ctx.lineTo(cx + 4, baseY - hd - rh + 2);
    ctx.moveTo(cx + 4, baseY - hd - rh - 5);
    ctx.lineTo(cx - 4, baseY - hd - rh + 2);
    ctx.stroke();
  }
}

function drawSpecificBuildingProps(ctx, kind, cx, by, style, ownerHex) {
  ctx.save();
  if (kind === "headquarters") {
    // Grosses Hauptquartier-Kastell mit Doppeltuermen & Torbogen
    drawIsoBox(ctx, cx, by, 68, 30, 26, style.wallFront, style.wallSide, style.wallTrim, "#24190f");
    drawFactionRoof(ctx, cx, by - 26, 68, 30, style, 0.9);
    // Zwei Flankentuerme
    drawIsoBox(ctx, cx - 26, by - 4, 18, 12, 36, style.wallFront, style.wallSide, null, "#24190f");
    drawFactionRoof(ctx, cx - 26, by - 40, 20, 14, style, 0.85);
    drawIsoBox(ctx, cx + 26, by - 4, 18, 12, 36, style.wallFront, style.wallSide, null, "#24190f");
    drawFactionRoof(ctx, cx + 26, by - 40, 20, 14, style, 0.85);
    // Torbogen
    ctx.fillStyle = "#2b1b0e";
    ctx.beginPath();
    ctx.arc(cx - 6, by - 6, 7, Math.PI, 0);
    ctx.lineTo(cx + 1, by - 1);
    ctx.lineTo(cx - 13, by - 1);
    ctx.closePath();
    ctx.fill();
    // Wappen-Banner
    ctx.fillStyle = ownerHex || "#2f6fed";
    ctx.fillRect(cx + 10, by - 24, 7, 13);
  } else if (kind.endsWith("_mine")) {
    // Bergwerk-Stollen im Fels mit Holzgeruest, Lore & Rohstoff-Emblem
    ctx.fillStyle = "#5c5750";
    ctx.strokeStyle = "#292622";
    ctx.lineWidth = 1.6;
    ctx.beginPath();
    ctx.moveTo(cx - 28, by + 2);
    ctx.lineTo(cx - 18, by - 26);
    ctx.lineTo(cx + 4, by - 34);
    ctx.lineTo(cx + 26, by - 20);
    ctx.lineTo(cx + 30, by + 2);
    ctx.closePath();
    ctx.fill();
    ctx.stroke();
    // Stollen-Eingang mit Holzbalken
    ctx.fillStyle = "#161210";
    ctx.fillRect(cx - 11, by - 18, 18, 19);
    ctx.strokeStyle = "#7a522a";
    ctx.lineWidth = 3.5;
    ctx.strokeRect(cx - 12, by - 19, 20, 20);
    // Schienen + gefuellte Lore
    ctx.strokeStyle = "#8f98a1";
    ctx.lineWidth = 1.6;
    ctx.beginPath();
    ctx.moveTo(cx - 3, by + 1);
    ctx.lineTo(cx + 14, by + 8);
    ctx.stroke();
    const oreCol =
      kind === "coal_mine"
        ? "#1f2228"
        : kind === "iron_mine"
          ? "#a35b3c"
          : kind === "gold_mine"
            ? "#f7cb38"
            : "#b4bcc4";
    ctx.fillStyle = "#5e432a";
    ctx.fillRect(cx + 4, by - 3, 12, 7);
    ctx.fillStyle = oreCol;
    ctx.beginPath();
    ctx.arc(cx + 10, by - 4, 5, Math.PI, 0);
    ctx.fill();
  } else if (kind === "mill") {
    // Windmuehlen-Turm (Fluegel werden live animiert!)
    drawIsoBox(ctx, cx, by, 34, 18, 34, style.wallFront, style.wallSide, null, "#261b10");
    drawFactionRoof(ctx, cx, by - 34, 34, 18, style, 0.85);
    ctx.fillStyle = "#3a2513";
    ctx.fillRect(cx - 10, by - 12, 7, 11);
  } else if (kind === "sawmill") {
    // Saegewerk mit langem Dach, Holzstapel und Gatter
    drawIsoBox(ctx, cx - 4, by, 48, 22, 18, style.wallFront, style.wallSide, null, "#261b10");
    drawFactionRoof(ctx, cx - 4, by - 18, 50, 24, style, 0.85);
    // Stapel Baumstaemme + frische Bretter davor
    ctx.fillStyle = "#613a19";
    for (let i = 0; i < 3; i++) {
      ctx.fillRect(cx + 12, by - 3 - i * 4, 16, 3.5);
    }
    ctx.fillStyle = "#edd39b";
    ctx.fillRect(cx - 26, by - 2, 16, 5);
    ctx.strokeStyle = "#7a5321";
    ctx.strokeRect(cx - 26, by - 2, 16, 5);
  } else if (kind === "iron_smelter" || kind === "armory" || kind === "metalworks" || kind === "mint") {
    // Schmiede / Schmelze / Muenzpraegerei mit gemauertem Hochofen-Schornstein
    drawIsoBox(ctx, cx, by, 46, 22, 20, style.wallFront, style.wallSide, null, "#261b10");
    drawFactionRoof(ctx, cx, by - 20, 48, 24, style, 0.9);
    // Schornstein
    drawIsoBox(ctx, cx + 14, by - 14, 11, 8, 24, "#6e655e", "#4d4641", "#2e2824", "#1f1916");
    // Gluehende Ofenoeffnung
    ctx.fillStyle = kind === "mint" ? "#f7cb38" : "#ff6b1a";
    ctx.beginPath();
    ctx.arc(cx - 10, by - 8, 5.5, Math.PI, 0);
    ctx.fill();
  } else if (kind === "bakery" || kind === "brewery") {
    drawIsoBox(ctx, cx, by, 44, 22, 19, style.wallFront, style.wallSide, null, "#261b10");
    drawFactionRoof(ctx, cx, by - 19, 46, 24, style, 0.9);
    // Backofen-Kuppel / Braukessel
    ctx.fillStyle = kind === "bakery" ? "#a65632" : "#b87333";
    ctx.beginPath();
    ctx.arc(cx + 16, by - 7, 8, Math.PI, 0);
    ctx.lineTo(cx + 24, by - 1);
    ctx.lineTo(cx + 8, by - 1);
    ctx.closePath();
    ctx.fill();
    ctx.strokeStyle = "#3a1e10";
    ctx.stroke();
  } else if (kind === "farm" || kind === "pig_farm" || kind === "donkey_breeder") {
    // Großes Gehoeft mit Scheune & eingezäunter Koppel
    drawIsoBox(ctx, cx - 8, by - 2, 46, 22, 22, style.wallFront, style.wallSide, null, "#261b10");
    drawFactionRoof(ctx, cx - 8, by - 24, 48, 24, style, 0.95);
    // Holzzaun / Koppel rechts
    ctx.strokeStyle = "#6e4722";
    ctx.lineWidth = 2;
    ctx.strokeRect(cx + 10, by - 10, 22, 12);
    if (kind === "donkey_breeder") {
      // Kleiner grauer Esel in der Koppel
      ctx.fillStyle = "#8a857e";
      ctx.fillRect(cx + 16, by - 7, 9, 5);
      ctx.fillRect(cx + 23, by - 10, 4, 4);
    } else if (kind === "pig_farm") {
      ctx.fillStyle = "#e89ca8";
      ctx.beginPath();
      ctx.ellipse(cx + 20, by - 4, 4.5, 3, 0, 0, Math.PI * 2);
      ctx.fill();
    } else {
      // Goldene Heuballen
      ctx.fillStyle = "#e3b744";
      ctx.beginPath();
      ctx.arc(cx + 20, by - 4, 5, 0, Math.PI * 2);
      ctx.fill();
    }
  } else if (kind === "harbor" || kind === "shipyard") {
    // Hafen / Werft mit Holzsteg, Kran und Bootsrumpf
    drawIsoBox(ctx, cx - 6, by - 2, 52, 24, 20, style.wallFront, style.wallSide, null, "#261b10");
    drawFactionRoof(ctx, cx - 6, by - 22, 54, 26, style, 0.85);
    // Holzkai
    ctx.fillStyle = "#7a532d";
    ctx.fillRect(cx - 28, by + 1, 56, 7);
    ctx.strokeStyle = "#362210";
    ctx.strokeRect(cx - 28, by + 1, 56, 7);
    // Holzkran
    ctx.strokeStyle = "#4d3116";
    ctx.lineWidth = 2.6;
    ctx.beginPath();
    ctx.moveTo(cx + 20, by + 2);
    ctx.lineTo(cx + 20, by - 26);
    ctx.lineTo(cx + 32, by - 20);
    ctx.stroke();
  } else if (kind === "barracks" || kind === "guardhouse" || kind === "watchtower" || kind === "fortress") {
    // Militaergebaeude mit Zinnen, Steinmauer & Spielerbanner
    const tiers = { barracks: [34, 18, 22], guardhouse: [40, 20, 26], watchtower: [36, 20, 38], fortress: [64, 28, 34] };
    const [w, d, h] = tiers[kind];
    drawIsoBox(ctx, cx, by, w, d, h, "#9da2a8", "#70767d", "#b5bac0", "#2a2e33");
    // Zinnen
    ctx.fillStyle = "#c2c7cc";
    for (let x = -w * 0.42; x <= w * 0.42; x += 9) {
      ctx.fillRect(cx + x - 2.5, by - h - d * 0.5 - 5, 5, 6);
    }
    if (kind === "fortress") {
      drawIsoBox(ctx, cx - 22, by - 6, 16, 12, 42, "#a6abb0", "#767c82", "#c2c7cc", "#2a2e33");
      drawIsoBox(ctx, cx + 22, by - 6, 16, 12, 42, "#a6abb0", "#767c82", "#c2c7cc", "#2a2e33");
    }
    // Wappen-Flagge
    ctx.strokeStyle = "#3a2b1c";
    ctx.lineWidth = 2;
    ctx.beginPath();
    ctx.moveTo(cx, by - h - 8);
    ctx.lineTo(cx, by - h - 26);
    ctx.stroke();
    ctx.fillStyle = ownerHex || "#2f6fed";
    ctx.beginPath();
    ctx.moveTo(cx, by - h - 26);
    ctx.lineTo(cx + 13, by - h - 21);
    ctx.lineTo(cx, by - h - 16);
    ctx.closePath();
    ctx.fill();
  } else if (kind === "catapult") {
    // Steinsockel + Holz-Katapultarm mit Wurfschale
    drawIsoBox(ctx, cx, by, 38, 20, 12, "#8f9499", "#656b70", "#adb2b8", "#2b2f33");
    ctx.strokeStyle = "#5c3919";
    ctx.lineWidth = 3.2;
    ctx.beginPath();
    ctx.moveTo(cx - 10, by - 14);
    ctx.lineTo(cx + 12, by - 34);
    ctx.moveTo(cx - 12, by - 12);
    ctx.lineTo(cx + 12, by - 12);
    ctx.stroke();
    ctx.fillStyle = "#7a828a";
    ctx.beginPath();
    ctx.arc(cx + 12, by - 35, 4.5, 0, Math.PI * 2);
    ctx.fill();
  } else if (kind === "lookout_tower") {
    // Hoher Spaehturm aus Holz mit Plattform
    ctx.strokeStyle = "#59391b";
    ctx.lineWidth = 3;
    ctx.beginPath();
    ctx.moveTo(cx - 10, by);
    ctx.lineTo(cx - 5, by - 38);
    ctx.moveTo(cx + 10, by);
    ctx.lineTo(cx + 5, by - 38);
    ctx.stroke();
    drawIsoBox(ctx, cx, by - 34, 22, 12, 9, style.wallFront, style.wallSide, null, "#261b10");
    drawFactionRoof(ctx, cx, by - 43, 24, 14, style, 0.85);
  } else if (kind === "well") {
    // Steinbrunnen mit Holzueberdachung & Kurbel
    ctx.fillStyle = "#8a9198";
    ctx.strokeStyle = "#33383d";
    ctx.lineWidth = 1.4;
    ctx.beginPath();
    ctx.ellipse(cx, by - 2, 13, 7, 0, 0, Math.PI * 2);
    ctx.fill();
    ctx.stroke();
    ctx.fillStyle = "#226594";
    ctx.beginPath();
    ctx.ellipse(cx, by - 4, 9, 4.5, 0, 0, Math.PI * 2);
    ctx.fill();
    ctx.strokeStyle = "#5c391b";
    ctx.lineWidth = 2.4;
    ctx.beginPath();
    ctx.moveTo(cx - 10, by - 3);
    ctx.lineTo(cx - 10, by - 22);
    ctx.moveTo(cx + 10, by - 3);
    ctx.lineTo(cx + 10, by - 22);
    ctx.stroke();
    drawFactionRoof(ctx, cx, by - 20, 26, 14, style, 0.72);
  } else if (kind === "storehouse") {
    drawIsoBox(ctx, cx, by, 58, 26, 24, style.wallFront, style.wallSide, null, "#261b10");
    drawFactionRoof(ctx, cx, by - 24, 60, 28, style, 0.9);
    // Doppelte Laderampe + Kisten
    ctx.fillStyle = "#4d321b";
    ctx.fillRect(cx - 14, by - 14, 11, 13);
    ctx.fillStyle = "#c99a5b";
    ctx.fillRect(cx + 8, by - 7, 9, 7);
    ctx.strokeStyle = "#5c3a14";
    ctx.strokeRect(cx + 8, by - 7, 9, 7);
  } else {
    // Huette / Werkstatt (Holzfaeller, Forsthaus, Steinbruch, Fischer, Jaeger, Metzgerei)
    const tier = buildingSizeTier(kind);
    const w = tier === "house" ? 44 : 36;
    const d = tier === "house" ? 21 : 18;
    const h = tier === "house" ? 20 : 16;
    drawIsoBox(ctx, cx, by, w, d, h, style.wallFront, style.wallSide, null, "#261b10");
    drawFactionRoof(ctx, cx, by - h, w + 2, d + 2, style, 0.95);
    // Tuer & warm beleuchtetes Fenster
    ctx.fillStyle = "#472d16";
    ctx.fillRect(cx - 11, by - 11, 7, 10);
    ctx.fillStyle = "#ffd97d";
    ctx.fillRect(cx + 5, by - 12, 6, 5);

    if (kind === "woodcutter") {
      // Hackklotz & Axt vor der Huette
      ctx.fillStyle = "#6e4320";
      ctx.fillRect(cx + 15, by - 5, 7, 6);
    } else if (kind === "forester") {
      // Kleine Setzlinge im Kasten
      ctx.fillStyle = "#3f8c30";
      ctx.beginPath();
      ctx.arc(cx + 18, by - 5, 5, 0, Math.PI * 2);
      ctx.fill();
    } else if (kind === "quarry") {
      // Behauener Steinblock
      ctx.fillStyle = "#9aa3ab";
      ctx.fillRect(cx + 14, by - 6, 10, 7);
    } else if (kind === "fisher") {
      // Angelrute & Fischkorb
      ctx.strokeStyle = "#634121";
      ctx.lineWidth = 1.6;
      ctx.beginPath();
      ctx.moveTo(cx + 16, by - 2);
      ctx.lineTo(cx + 26, by - 16);
      ctx.stroke();
    } else if (kind === "hunter") {
      // Geweih ueber der Tuer
      ctx.strokeStyle = "#d9c29c";
      ctx.lineWidth = 1.4;
      ctx.beginPath();
      ctx.moveTo(cx - 11, by - 13);
      ctx.lineTo(cx - 14, by - 17);
      ctx.moveTo(cx - 5, by - 13);
      ctx.lineTo(cx - 2, by - 17);
      ctx.stroke();
    }
  }
  ctx.restore();
}

function getBuildingSprite(kind, faction, ownerHex, constructionStage) {
  const key = `${kind}|${faction}|${ownerHex || ""}|${constructionStage}`;
  const cached = buildingCache.get(key);
  if (cached) return cached;

  // 2x Supersampling Offscreen-Canvas (192x192 -> logisch 96x96)
  const canvas = document.createElement("canvas");
  canvas.width = 192;
  canvas.height = 192;
  const ctx = canvas.getContext("2d");
  ctx.scale(2, 2);

  const cx = 48;
  const by = 72;
  const style = factionStyle(faction);

  // Weicher Kontaktschatten
  ctx.fillStyle = "rgba(0, 0, 0, 0.30)";
  ctx.beginPath();
  ctx.ellipse(cx + 4, by + 3, 28, 12, 0, 0, Math.PI * 2);
  ctx.fill();

  if (constructionStage === 1) {
    // Baustufe 1 (0-24%): Planierter Bauplatz, Schnurgeruest, Pfloecke & Bretterstapel (#53)
    ctx.fillStyle = "#8a6d48";
    ctx.beginPath();
    ctx.ellipse(cx, by, 25, 11.5, 0, 0, Math.PI * 2);
    ctx.fill();
    ctx.strokeStyle = "#4d351d";
    ctx.lineWidth = 1.5;
    ctx.stroke();
    ctx.fillStyle = "#e6c98e";
    ctx.fillRect(cx - 17, by - 5, 14, 5);
    ctx.strokeRect(cx - 17, by - 5, 14, 5);
    ctx.fillStyle = "#9da5ad";
    ctx.fillRect(cx + 4, by - 4, 10, 5);
    ctx.strokeRect(cx + 4, by - 4, 10, 5);
    ctx.fillStyle = "#5c3b1e";
    for (const [px, py] of [[-18, -2], [18, -2], [0, -10], [0, 7]]) {
      ctx.fillRect(cx + px - 1.5, by + py - 7, 3, 8);
    }
  } else if (constructionStage === 2) {
    // Baustufe 2 (25-49%): Steinsockel & aufgerichtetes Holz-Staenderwerk (#53)
    drawIsoBox(ctx, cx, by, 42, 20, 7, "#918c84", "#6e6a64", "#aba69e", "#383531", "masonry");
    ctx.strokeStyle = "#6e4722";
    ctx.lineWidth = 2.2;
    ctx.beginPath();
    ctx.moveTo(cx - 19, by - 7);
    ctx.lineTo(cx - 19, by - 28);
    ctx.lineTo(cx, by - 36);
    ctx.lineTo(cx + 19, by - 28);
    ctx.lineTo(cx + 19, by - 7);
    ctx.moveTo(cx - 19, by - 20);
    ctx.lineTo(cx + 19, by - 20);
    ctx.moveTo(cx, by - 3);
    ctx.lineTo(cx, by - 36);
    ctx.stroke();
  } else if (constructionStage === 3) {
    // Baustufe 3 (50-74%): Halbfertige Fachwerk-/Steinmauern & Dachstuhl-Sparren (#53)
    const wallKind = style.faction === "vikings" || style.faction === "japanese" ? "timber" : "masonry";
    drawIsoBox(ctx, cx, by, 44, 21, 16, style.wallFront, style.wallSide, null, "#3a2715", wallKind);
    ctx.strokeStyle = "#69411d";
    ctx.lineWidth = 2;
    for (let i = -2; i <= 2; i++) {
      ctx.beginPath();
      ctx.moveTo(cx + i * 8, by - 16 - Math.abs(i) * 1.8);
      ctx.lineTo(cx, by - 37);
      ctx.stroke();
    }
  } else if (constructionStage === 4) {
    // Baustufe 4 (75-99%): Fast fertiger Bau mit Dachhaelfte & Baugeruest (#53)
    const wallKind = style.faction === "vikings" || style.faction === "japanese" ? "timber" : "masonry";
    drawIsoBox(ctx, cx, by, 46, 22, 19, style.wallFront, style.wallSide, null, "#2c1e10", wallKind);
    drawFactionRoof(ctx, cx, by - 19, 46, 22, style, 0.85);
    // Seitliches Baugeruest + Leiter
    ctx.strokeStyle = "#7a5128";
    ctx.lineWidth = 1.6;
    ctx.beginPath();
    ctx.moveTo(cx - 25, by + 1);
    ctx.lineTo(cx - 25, by - 26);
    ctx.moveTo(cx - 19, by + 2);
    ctx.lineTo(cx - 19, by - 24);
    for (let r = 0; r < 5; r++) {
      ctx.moveTo(cx - 25, by - 3 - r * 5);
      ctx.lineTo(cx - 19, by - 2 - r * 5);
    }
    ctx.stroke();
  } else if (constructionStage === "burning") {
    // Brennende Ruine: verkohlte Mauerreste & Asche (#53 & #54)
    ctx.fillStyle = "rgba(18, 14, 10, 0.72)";
    ctx.beginPath();
    ctx.ellipse(cx, by + 1, 26, 11.5, 0, 0, Math.PI * 2);
    ctx.fill();
    drawIsoBox(ctx, cx - 3, by, 38, 18, 11, "#3b3530", "#26221e", "#1c1916", "#120f0d", "masonry");
    // Eingestuerzte Dachbalken
    ctx.strokeStyle = "#291a0d";
    ctx.lineWidth = 2.6;
    ctx.beginPath();
    ctx.moveTo(cx - 18, by - 8);
    ctx.lineTo(cx + 8, by - 18);
    ctx.moveTo(cx + 16, by - 6);
    ctx.lineTo(cx - 6, by - 16);
    ctx.stroke();
  } else {
    // Fertiges 32-Typ × 4-Volk HD-Gebaeude
    drawSpecificBuildingProps(ctx, kind, cx, by, style, ownerHex);
  }

  buildingCache.set(key, canvas);
  return canvas;
}

export function drawHdBurningFlames(ctx, sx, sy, z, timeSec, seedId = 1) {
  ctx.save();
  for (let i = 0; i < 4; i++) {
    const p = (timeSec * 1.1 + i * 0.25 + seedId * 0.13) % 1;
    const rx = sx + Math.sin(p * 6 + i * 2) * 7 * z;
    const ry = sy - (16 + p * 26) * z;
    ctx.fillStyle = `rgba(48, 44, 42, ${((1 - p) * 0.55).toFixed(2)})`;
    ctx.beginPath();
    ctx.arc(rx, ry, (4 + p * 7) * z, 0, Math.PI * 2);
    ctx.fill();
  }
  const flicker = Math.sin(timeSec * 16 + seedId) * 2.5 * z;
  const flames = [
    [-9, -6, 13],
    [0, -9, 17],
    [9, -5, 12],
  ];
  for (const [fx, fy, fh] of flames) {
    ctx.fillStyle = "rgba(232, 68, 22, 0.9)";
    ctx.beginPath();
    ctx.moveTo(sx + (fx - 5) * z, sy + fy * z);
    ctx.quadraticCurveTo(sx + fx * z + flicker * 0.4, sy + (fy - fh) * z, sx + (fx + 5) * z, sy + fy * z);
    ctx.closePath();
    ctx.fill();

    ctx.fillStyle = "rgba(255, 214, 72, 0.92)";
    ctx.beginPath();
    ctx.moveTo(sx + (fx - 2.6) * z, sy + fy * z);
    ctx.quadraticCurveTo(sx + fx * z - flicker * 0.3, sy + (fy - fh * 0.65) * z, sx + (fx + 2.6) * z, sy + fy * z);
    ctx.closePath();
    ctx.fill();
  }
  ctx.restore();
}

export function drawHdBuilding(ctx, ent, sx, sy, z, timeSec) {
  const k = ent.kind;
  const isBurning = Boolean(k.burning);
  const stage = isBurning
    ? "burning"
    : k.under_construction
      ? k.progress_pct < 25
        ? 1
        : k.progress_pct < 50
          ? 2
          : k.progress_pct < 75
            ? 3
            : 4
      : 0;
  const sprite = getBuildingSprite(k.kind, k.faction, ent.color_hex, stage);
  const drawSize = 96 * z;
  ctx.drawImage(sprite, sx - drawSize * 0.5, sy - drawSize * 0.75, drawSize, drawSize);

  if (isBurning) {
    drawHdBurningFlames(ctx, sx, sy, z, timeSec, k.id || 1);
    return;
  }

  // Live-Animationen fuer fertige Gebaeude (Windmuehlenfluegel, Rauch, Fortschritt)
  if (k.under_construction) {
    // Baufortschrittsbalken + geliefertes Baumaterial
    const bw = 42 * z;
    ctx.fillStyle = "rgba(18, 13, 8, 0.85)";
    ctx.fillRect(sx - bw * 0.5, sy - 44 * z, bw, 6 * z);
    ctx.fillStyle = "#52f28a";
    ctx.fillRect(sx - bw * 0.5 + 1, sy - 44 * z + 1, ((bw - 2) * k.progress_pct) / 100, 4 * z);
  } else {
    if (k.kind === "mill") {
      // Rotierende Windmuehlenfluegel
      ctx.save();
      ctx.translate(sx - 2 * z, sy - 34 * z);
      ctx.rotate(timeSec * 1.4 + k.id);
      ctx.strokeStyle = "#543417";
      ctx.lineWidth = Math.max(1.5, 2.2 * z);
      for (let i = 0; i < 4; i++) {
        ctx.rotate(Math.PI * 0.5);
        ctx.beginPath();
        ctx.moveTo(0, 0);
        ctx.lineTo(0, -18 * z);
        ctx.stroke();
        ctx.fillStyle = "rgba(247, 237, 214, 0.9)";
        ctx.fillRect(1 * z, -17 * z, 5 * z, 12 * z);
      }
      ctx.restore();
    } else if (
      ["iron_smelter", "armory", "metalworks", "mint", "bakery", "brewery"].includes(k.kind) &&
      !k.wait_reason
    ) {
      // Aufsteigende Rauchwoelkchen aus dem Schornstein
      for (let i = 0; i < 3; i++) {
        const phase = (timeSec * 0.65 + i * 0.33 + k.id * 0.17) % 1;
        const rx = sx + (14 + Math.sin(phase * 5 + k.id) * 4) * z;
        const ry = sy - (40 + phase * 22) * z;
        ctx.fillStyle = `rgba(225, 222, 218, ${(1 - phase) * 0.45})`;
        ctx.beginPath();
        ctx.arc(rx, ry, (3 + phase * 5) * z, 0, Math.PI * 2);
        ctx.fill();
      }
    }

    // Garnisons-Abzeichen bei Militaergebaeuden
    if (k.garrison_count > 0) {
      ctx.fillStyle = "rgba(18, 13, 8, 0.85)";
      ctx.beginPath();
      ctx.arc(sx - 18 * z, sy - 38 * z, 7 * z, 0, Math.PI * 2);
      ctx.fill();
      ctx.fillStyle = "#ffd24d";
      ctx.font = `bold ${Math.max(8, Math.round(9 * z))}px sans-serif`;
      ctx.textAlign = "center";
      ctx.textBaseline = "middle";
      ctx.fillText(String(k.garrison_count), sx - 18 * z, sy - 38 * z);
    }

    if (k.wait_reason) {
      ctx.fillStyle = "#ffb703";
      ctx.strokeStyle = "#2b1c08";
      ctx.lineWidth = 1.2;
      ctx.beginPath();
      ctx.arc(sx + 18 * z, sy - 36 * z, 5.5 * z, 0, Math.PI * 2);
      ctx.fill();
      ctx.stroke();
    }
  }

  if (ent.label && z >= 0.82) {
    ctx.fillStyle = "rgba(18, 13, 8, 0.78)";
    ctx.font = `600 ${Math.max(9, Math.round(9.5 * z))}px sans-serif`;
    ctx.textAlign = "center";
    const tw = ctx.measureText(ent.label).width + 8;
    ctx.fillRect(sx - tw / 2, sy + 7 * z, tw, 12.5 * z);
    ctx.fillStyle = "#f7e6c4";
    ctx.fillText(ent.label, sx, sy + 16 * z);
  }
}

export function drawHdTree(ctx, stage, sx, sy, z, theme, seedKey) {
  const species = theme === "winter" ? "fir" : theme === "wasteland" ? "palm" : (seedKey % 3 === 0 ? "pine" : "oak");
  const key = `${species}|${stage}`;
  let sprite = treeCache.get(key);
  if (!sprite) {
    sprite = document.createElement("canvas");
    sprite.width = 96;
    sprite.height = 112;
    const g = sprite.getContext("2d");
    g.scale(2, 2);
    const cx = 24;
    const by = 48;
    const s = 0.55 + stage * 0.22;

    // Kontaktschatten
    g.fillStyle = "rgba(0, 0, 0, 0.26)";
    g.beginPath();
    g.ellipse(cx + 4 * s, by + 1, 13 * s, 5 * s, 0, 0, Math.PI * 2);
    g.fill();

    // Stamm mit Wurzelanlauf & Rindenstruktur (#53)
    g.fillStyle = "#5c391d";
    g.beginPath();
    g.moveTo(cx - 4.2 * s, by + 1);
    g.lineTo(cx - 2.4 * s, by - 14 * s);
    g.lineTo(cx + 2.4 * s, by - 14 * s);
    g.lineTo(cx + 4.0 * s, by + 1);
    g.closePath();
    g.fill();
    g.strokeStyle = "#3b2310";
    g.lineWidth = 0.8;
    g.beginPath();
    g.moveTo(cx - 0.8 * s, by - 1);
    g.lineTo(cx - 0.5 * s, by - 12 * s);
    g.stroke();

    // Kleine Natur-Deko am Stammfuss (Grasbueschel / Pilz / Bluete) (#53)
    g.fillStyle = species === "fir" ? "#d9edf7" : "#4b8c32";
    g.fillRect(cx - 7 * s, by - 1.5, 2.5 * s, 2.2);
    g.fillStyle = species === "palm" ? "#d9b066" : "#e35d4b";
    g.beginPath();
    g.arc(cx + 5.5 * s, by - 0.5, 1.5 * s, Math.PI, 0);
    g.fill();

    if (species === "pine" || species === "fir") {
      // Gestufte Nadelbaum-Krone (mit Schneekappen im Winter)
      const baseCols = species === "fir" ? ["#2b4a42", "#406b5e", "#eaf4fa"] : ["#1c421c", "#2d6328", "#438538"];
      for (let i = 0; i < 3; i++) {
        const yOff = by - (12 + i * 8) * s;
        const w = (14 - i * 3) * s;
        g.fillStyle = baseCols[i];
        g.beginPath();
        g.moveTo(cx, yOff - 12 * s);
        g.lineTo(cx + w, yOff);
        g.lineTo(cx - w, yOff);
        g.closePath();
        g.fill();
      }
    } else if (species === "palm") {
      g.strokeStyle = "#4d7a2d";
      g.lineWidth = 3 * s;
      for (let a = 0; a < 6; a++) {
        const ang = (a / 6) * Math.PI * 2;
        g.beginPath();
        g.moveTo(cx, by - 16 * s);
        g.quadraticCurveTo(
          cx + Math.cos(ang) * 9 * s,
          by - 22 * s,
          cx + Math.cos(ang) * 14 * s,
          by - 12 * s + Math.sin(ang) * 5 * s
        );
        g.stroke();
      }
    } else {
      // Mehrschichtige HD-Laubbaum-Krone (Eiche/Buche)
      g.fillStyle = "#1f4a1c";
      g.beginPath();
      g.arc(cx + 2 * s, by - 19 * s, 13 * s, 0, Math.PI * 2);
      g.fill();
      g.fillStyle = "#316e29";
      g.beginPath();
      g.arc(cx - 3 * s, by - 22 * s, 11 * s, 0, Math.PI * 2);
      g.fill();
      g.fillStyle = "#4d943c";
      g.beginPath();
      g.arc(cx - 5 * s, by - 25 * s, 7 * s, 0, Math.PI * 2);
      g.fill();
    }
    treeCache.set(key, sprite);
  }
  ctx.drawImage(sprite, sx - 24 * z, sy - 48 * z, 48 * z, 56 * z);
}

export function drawHdStone(ctx, remaining, sx, sy, z) {
  const key = String(Math.max(1, Math.min(6, remaining)));
  let sprite = stoneCache.get(key);
  if (!sprite) {
    sprite = document.createElement("canvas");
    sprite.width = 80;
    sprite.height = 64;
    const g = sprite.getContext("2d");
    g.scale(2, 2);
    const cx = 20;
    const by = 24;
    const s = 0.55 + remaining * 0.1;

    g.fillStyle = "rgba(0,0,0,0.24)";
    g.beginPath();
    g.ellipse(cx + 2, by + 2, 14 * s, 6 * s, 0, 0, Math.PI * 2);
    g.fill();

    // Facettierter HD-Granitfelsen (Licht- & Schattenflaeche)
    g.fillStyle = "#7a828a";
    g.strokeStyle = "#32373d";
    g.lineWidth = 1.1;
    g.beginPath();
    g.moveTo(cx - 13 * s, by + 2 * s);
    g.lineTo(cx - 8 * s, by - 11 * s);
    g.lineTo(cx + 4 * s, by - 14 * s);
    g.lineTo(cx + 14 * s, by + 1 * s);
    g.closePath();
    g.fill();
    g.stroke();

    // Helle Sonnenfacette links
    g.fillStyle = "#adb6bf";
    g.beginPath();
    g.moveTo(cx - 12 * s, by + 1 * s);
    g.lineTo(cx - 7 * s, by - 10 * s);
    g.lineTo(cx + 2 * s, by - 12 * s);
    g.lineTo(cx - 1 * s, by + 1 * s);
    g.closePath();
    g.fill();
    stoneCache.set(key, sprite);
  }
  ctx.drawImage(sprite, sx - 20 * z, sy - 24 * z, 40 * z, 32 * z);
}

export function drawHdWheat(ctx, stage, sx, sy, z, timeSec) {
  const sway = Math.sin(timeSec * 2.5 + sx * 0.05) * 2 * z;
  const h = (5 + stage * 3.5) * z;
  const col = stage >= 3 ? "#e5b83b" : stage === 2 ? "#c7b842" : "#6ea83b";
  ctx.strokeStyle = col;
  ctx.lineWidth = Math.max(1.2, 1.8 * z);
  for (let i = -3; i <= 3; i++) {
    const bx = sx + i * 3.2 * z;
    const by = sy + ((i % 2) * 2.5) * z;
    ctx.beginPath();
    ctx.moveTo(bx, by);
    ctx.lineTo(bx + sway, by - h);
    ctx.stroke();
  }
}

export function drawHdWareIcon(ctx, ware, x, y, scale) {
  const s = Math.max(3, 6 * scale);
  ctx.save();
  ctx.translate(x, y);
  ctx.lineWidth = 1;
  if (ware === "wood") {
    ctx.fillStyle = "#5c3618";
    ctx.strokeStyle = "#2b1708";
    ctx.beginPath();
    ctx.roundRect(-s * 1.15, -s * 0.45, s * 2.3, s * 0.9, s * 0.4);
    ctx.fill();
    ctx.stroke();
    ctx.fillStyle = "#d9b07a";
    ctx.beginPath();
    ctx.arc(s * 0.85, 0, s * 0.36, 0, Math.PI * 2);
    ctx.fill();
  } else if (ware === "plank") {
    ctx.fillStyle = "#ebd09c";
    ctx.strokeStyle = "#7a5321";
    ctx.fillRect(-s * 1.2, -s * 0.55, s * 2.4, s * 0.45);
    ctx.strokeRect(-s * 1.2, -s * 0.55, s * 2.4, s * 0.45);
    ctx.fillStyle = "#d8b473";
    ctx.fillRect(-s * 1.1, 0, s * 2.2, s * 0.45);
    ctx.strokeRect(-s * 1.1, 0, s * 2.2, s * 0.45);
  } else if (ware === "stone") {
    ctx.fillStyle = "#9aa2aa";
    ctx.strokeStyle = "#3a4046";
    ctx.beginPath();
    ctx.moveTo(-s, s * 0.4);
    ctx.lineTo(-s * 0.4, -s * 0.7);
    ctx.lineTo(s * 0.7, -s * 0.5);
    ctx.lineTo(s, s * 0.4);
    ctx.closePath();
    ctx.fill();
    ctx.stroke();
  } else if (ware === "bread" || ware === "grain" || ware === "flour") {
    ctx.fillStyle = ware === "flour" ? "#f7f3e8" : ware === "grain" ? "#e5c147" : "#cf892f";
    ctx.strokeStyle = "#6e4710";
    ctx.beginPath();
    ctx.ellipse(0, 0, s, s * 0.62, 0, 0, Math.PI * 2);
    ctx.fill();
    ctx.stroke();
  } else if (ware === "meat" || ware === "pig") {
    ctx.fillStyle = ware === "pig" ? "#eba2af" : "#c7483e";
    ctx.strokeStyle = "#5c1b16";
    ctx.beginPath();
    ctx.ellipse(0, 0, s * 0.9, s * 0.6, 0, 0, Math.PI * 2);
    ctx.fill();
    ctx.stroke();
  } else if (ware === "fish") {
    ctx.fillStyle = "#5ca9d6";
    ctx.strokeStyle = "#1c4966";
    ctx.beginPath();
    ctx.ellipse(0, 0, s, s * 0.5, 0, 0, Math.PI * 2);
    ctx.fill();
    ctx.stroke();
  } else if (ware === "water" || ware === "beer") {
    ctx.fillStyle = ware === "beer" ? "#d9922b" : "#3a9ad9";
    ctx.strokeStyle = "#1f2e3b";
    ctx.fillRect(-s * 0.55, -s * 0.75, s * 1.1, s * 1.4);
    ctx.strokeRect(-s * 0.55, -s * 0.75, s * 1.1, s * 1.4);
  } else if (ware === "coal") {
    ctx.fillStyle = "#26282e";
    ctx.strokeStyle = "#0b0c0e";
    ctx.beginPath();
    ctx.arc(0, 0, s * 0.78, 0, Math.PI * 2);
    ctx.fill();
    ctx.stroke();
  } else if (ware === "iron_ore" || ware === "iron_bar") {
    ctx.fillStyle = ware === "iron_bar" ? "#b8c2cc" : "#9c563a";
    ctx.strokeStyle = "#2b3036";
    ctx.fillRect(-s * 0.9, -s * 0.45, s * 1.8, s * 0.9);
    ctx.strokeRect(-s * 0.9, -s * 0.45, s * 1.8, s * 0.9);
  } else if (ware === "gold_coin" || ware === "gold_ore") {
    ctx.fillStyle = "#f7cc42";
    ctx.strokeStyle = "#8a6209";
    ctx.beginPath();
    ctx.arc(0, 0, s * 0.78, 0, Math.PI * 2);
    ctx.fill();
    ctx.stroke();
  } else if (ware === "sword" || ware === "shield") {
    ctx.fillStyle = "#c8d2dc";
    ctx.strokeStyle = "#2d353d";
    if (ware === "sword") {
      ctx.beginPath();
      ctx.moveTo(-s, s * 0.6);
      ctx.lineTo(s, -s * 0.8);
      ctx.lineWidth = 2;
      ctx.stroke();
    } else {
      ctx.beginPath();
      ctx.arc(0, 0, s * 0.8, 0, Math.PI * 2);
      ctx.fill();
      ctx.stroke();
    }
  } else {
    // Werkzeuge / Boot
    ctx.fillStyle = "#7a98b0";
    ctx.strokeStyle = "#21303d";
    ctx.fillRect(-s * 0.75, -s * 0.65, s * 1.5, s * 1.3);
    ctx.strokeRect(-s * 0.75, -s * 0.65, s * 1.5, s * 1.3);
  }
  ctx.restore();
}

export function drawHdWorker(ctx, ent, sx, sy, z, timeSec) {
  const k = ent.kind;
  const moving = k.anim_state === "walk" || k.anim_state === "carry" || k.anim_state === "combat";
  const bob = moving ? Math.abs(Math.sin(timeSec * 11 + k.id)) * 2.4 * z : 0;

  // Kontaktschatten
  ctx.fillStyle = "rgba(0, 0, 0, 0.30)";
  ctx.beginPath();
  ctx.ellipse(sx, sy + 2 * z, 6.5 * z, 3 * z, 0, 0, Math.PI * 2);
  ctx.fill();

  if (k.kind === "donkey") {
    // 4-beiniger Packesel mit Ohren & Satteltaschen!
    const stride = Math.sin(timeSec * 10 + k.id) * 2.2 * z;
    ctx.strokeStyle = "#4d4a46";
    ctx.lineWidth = Math.max(1.2, 1.8 * z);
    ctx.beginPath();
    ctx.moveTo(sx - 5 * z, sy - 4 * z);
    ctx.lineTo(sx - 5 * z - stride, sy + 2 * z);
    ctx.moveTo(sx + 5 * z, sy - 4 * z);
    ctx.lineTo(sx + 5 * z + stride, sy + 2 * z);
    ctx.stroke();

    ctx.fillStyle = "#918c84";
    ctx.strokeStyle = "#33302c";
    ctx.lineWidth = 1.1;
    ctx.beginPath();
    ctx.ellipse(sx, sy - 7 * z - bob * 0.4, 8 * z, 4.5 * z, 0, 0, Math.PI * 2);
    ctx.fill();
    ctx.stroke();
    // Kopf + lange Ohren
    ctx.beginPath();
    ctx.arc(sx + 7 * z, sy - 11 * z - bob * 0.4, 3.3 * z, 0, Math.PI * 2);
    ctx.fill();
    ctx.stroke();
    ctx.beginPath();
    ctx.moveTo(sx + 6 * z, sy - 14 * z);
    ctx.lineTo(sx + 4.5 * z, sy - 19 * z);
    ctx.moveTo(sx + 8 * z, sy - 14 * z);
    ctx.lineTo(sx + 9.5 * z, sy - 19 * z);
    ctx.stroke();
    if (k.carrying) {
      drawHdWareIcon(ctx, k.carrying, sx, sy - 13 * z - bob * 0.4, z * 0.9);
    }
    return;
  }

  // Beine (animierter Schritt)
  const leg = moving ? Math.sin(timeSec * 12 + k.id) * 2.5 * z : 0;
  ctx.strokeStyle = "#2b2016";
  ctx.lineWidth = Math.max(1.2, 2 * z);
  ctx.beginPath();
  ctx.moveTo(sx - 1.5 * z, sy - 3 * z);
  ctx.lineTo(sx - 2 * z - leg, sy + 1.5 * z);
  ctx.moveTo(sx + 1.5 * z, sy - 3 * z);
  ctx.lineTo(sx + 2 * z + leg, sy + 1.5 * z);
  ctx.stroke();

  // Tunika / Ruestung je nach Beruf
  const isSoldier = ["private", "private_first_class", "sergeant", "officer", "general"].includes(k.kind);
  ctx.fillStyle = isSoldier ? "#8f98a3" : ent.color_hex || "#2f6fed";
  ctx.strokeStyle = "#1a130b";
  ctx.lineWidth = 1.1;
  ctx.beginPath();
  ctx.roundRect(sx - 4.2 * z, sy - 13.5 * z - bob, 8.4 * z, 11.5 * z, 3 * z);
  ctx.fill();
  ctx.stroke();

  // Kopf
  ctx.fillStyle = "#f2c6a0";
  ctx.beginPath();
  ctx.arc(sx, sy - 16.5 * z - bob, 3.8 * z, 0, Math.PI * 2);
  ctx.fill();
  ctx.stroke();

  // Berufstypische Kopfbedeckung & 5 klar unterscheidbare Soldatenraenge (Helm/Schild/Helmbusch) (#53)
  if (isSoldier) {
    const rankInfo = {
      private: { helm: "#8e969e", shield: "#7a532d", shieldRim: "#4d3217", plume: null, cape: false, size: 3.4 },
      private_first_class: { helm: "#b2bcc6", shield: "#8f98a1", shieldRim: "#454d54", plume: null, cape: false, size: 3.8 },
      sergeant: { helm: "#c9b078", shield: "#b5bcc4", shieldRim: "#967432", plume: "#c9b078", cape: false, size: 4.1 },
      officer: { helm: "#e0c05a", shield: "#d4dce4", shieldRim: "#d4a12a", plume: "#d93b3b", cape: false, size: 4.4 },
      general: { helm: "#f7cf48", shield: "#f0c94a", shieldRim: "#8a5a08", plume: "#ff3b30", cape: true, size: 4.8 },
    }[k.kind] || { helm: "#c9d2db", shield: "#7a532d", shieldRim: "#3a2512", plume: null, cape: false, size: 3.6 };

    if (rankInfo.cape) {
      // Roter Generalsumhang
      ctx.fillStyle = "#b82424";
      ctx.beginPath();
      ctx.moveTo(sx - 4 * z, sy - 12 * z - bob);
      ctx.lineTo(sx - 6.8 * z, sy - 2 * z - bob);
      ctx.lineTo(sx + 4 * z, sy - 3 * z - bob);
      ctx.lineTo(sx + 4 * z, sy - 12 * z - bob);
      ctx.closePath();
      ctx.fill();
    }

    // Helm
    ctx.fillStyle = rankInfo.helm;
    ctx.strokeStyle = "#2b251e";
    ctx.lineWidth = 1;
    ctx.beginPath();
    ctx.arc(sx, sy - 17.5 * z - bob, 4.1 * z, Math.PI, 0);
    ctx.closePath();
    ctx.fill();
    ctx.stroke();

    // Rang-Helmbusch (Feldwebel / Offizier / General)
    if (rankInfo.plume) {
      ctx.fillStyle = rankInfo.plume;
      const ph = k.kind === "general" ? 5.2 * z : k.kind === "officer" ? 4.2 * z : 2.6 * z;
      ctx.beginPath();
      ctx.ellipse(sx, sy - (20 + (k.kind === "general" ? 2.5 : 1.5)) * z - bob, 2.2 * z, ph * 0.65, 0, 0, Math.PI * 2);
      ctx.fill();
      if (k.kind === "general") {
        ctx.fillStyle = ent.color_hex || "#2f6fed";
        ctx.fillRect(sx - 1 * z, sy - 24.5 * z - bob, 2 * z, 2.2 * z);
      }
    }

    // Rang-Schild mit Emblem
    ctx.fillStyle = rankInfo.shield;
    ctx.strokeStyle = rankInfo.shieldRim;
    ctx.lineWidth = Math.max(1, 1.3 * z);
    ctx.beginPath();
    ctx.ellipse(sx - 4.4 * z, sy - 8.5 * z - bob, rankInfo.size * 0.72 * z, rankInfo.size * z, 0, 0, Math.PI * 2);
    ctx.fill();
    ctx.stroke();
  } else if (k.kind === "geologist" || k.kind === "miner") {
    ctx.fillStyle = "#d9a23b";
    ctx.fillRect(sx - 4 * z, sy - 20 * z - bob, 8 * z, 2.5 * z);
  }

  // Aktive Aussenarbeits-Animation (Axt schwingen, Spitzhacke, Sense, Angel, Geologe)
  if (["chop", "mine_stone", "harvest", "survey", "fish"].includes(k.anim_state)) {
    const swing = Math.sin(timeSec * 14 + k.id) * 0.9;
    ctx.save();
    ctx.translate(sx + 4 * z, sy - 11 * z);
    ctx.rotate(swing);
    ctx.strokeStyle = k.anim_state === "fish" ? "#8c6239" : "#d9e0e6";
    ctx.lineWidth = Math.max(1.5, 2 * z);
    ctx.beginPath();
    ctx.moveTo(0, 0);
    ctx.lineTo(k.anim_state === "fish" ? 13 * z : 7 * z, -7 * z);
    ctx.stroke();
    ctx.restore();
  }

  if (k.carrying) {
    drawHdWareIcon(ctx, k.carrying, sx + 5.5 * z, sy - 13 * z - bob, z * 0.88);
  }
}

export function drawHdWildlife(ctx, ent, sx, sy, z, timeSec) {
  const k = ent.kind;
  const hop = Math.abs(Math.sin(timeSec * 5 + k.id)) * 2 * z;
  ctx.save();
  ctx.translate(sx, sy - hop);
  if (k.kind === "rabbit") {
    ctx.fillStyle = "#c9b89c";
    ctx.beginPath();
    ctx.ellipse(0, -2 * z, 4 * z, 2.8 * z, 0, 0, Math.PI * 2);
    ctx.fill();
    ctx.fillRect(-1 * z, -7 * z, 1.5 * z, 4 * z);
  } else if (k.kind === "fox") {
    ctx.fillStyle = "#cc5a24";
    ctx.beginPath();
    ctx.ellipse(0, -3 * z, 6 * z, 3 * z, 0, 0, Math.PI * 2);
    ctx.fill();
    ctx.fillStyle = "#ffffff";
    ctx.beginPath();
    ctx.arc(-6 * z, -3 * z, 2 * z, 0, Math.PI * 2);
    ctx.fill();
  } else if (k.kind === "deer") {
    ctx.fillStyle = "#8f6138";
    ctx.beginPath();
    ctx.ellipse(0, -6 * z, 7 * z, 3.8 * z, 0, 0, Math.PI * 2);
    ctx.fill();
    ctx.fillRect(4 * z, -12 * z, 2.5 * z, 6 * z);
    ctx.strokeStyle = "#4d3218";
    ctx.lineWidth = 1.2;
    ctx.beginPath();
    ctx.moveTo(5 * z, -12 * z);
    ctx.lineTo(8 * z, -16 * z);
    ctx.stroke();
  } else if (k.kind === "duck") {
    ctx.fillStyle = "#f2f0e6";
    ctx.beginPath();
    ctx.ellipse(0, -2 * z, 4.5 * z, 2.5 * z, 0, 0, Math.PI * 2);
    ctx.fill();
    ctx.fillStyle = "#e89223";
    ctx.fillRect(4 * z, -3.5 * z, 2.5 * z, 1.5 * z);
  } else {
    // Schaf
    ctx.fillStyle = "#f2eee4";
    ctx.beginPath();
    ctx.ellipse(0, -4 * z, 6 * z, 4 * z, 0, 0, Math.PI * 2);
    ctx.fill();
    ctx.fillStyle = "#2b2724";
    ctx.beginPath();
    ctx.arc(5.5 * z, -5 * z, 2.2 * z, 0, Math.PI * 2);
    ctx.fill();
  }
  ctx.restore();
}

export function drawHdResourceSign(ctx, ent, sx, sy, z) {
  const k = ent.kind;
  const h = (11 + k.size * 3) * z;
  ctx.strokeStyle = "#5c3b1e";
  ctx.lineWidth = Math.max(1.4, 2 * z);
  ctx.beginPath();
  ctx.moveTo(sx, sy + 2 * z);
  ctx.lineTo(sx, sy - h);
  ctx.stroke();

  const colorMap = {
    coal: "#22252b",
    iron_ore: "#b85d3b",
    gold_ore: "#f7cb38",
    granite: "#b0b8c2",
    water: "#3ba7e8",
  };
  const col = k.kind ? colorMap[k.kind] || "#d9c29c" : "#807568";
  const r = (3.5 + k.size * 1.4) * z;
  ctx.fillStyle = col;
  ctx.strokeStyle = "#f7eedb";
  ctx.lineWidth = 1.2;
  ctx.beginPath();
  ctx.arc(sx, sy - h - r * 0.5, r, 0, Math.PI * 2);
  ctx.fill();
  ctx.stroke();
  if (!k.kind) {
    // X fuer leeres Vorkommen
    ctx.strokeStyle = "#f7eedb";
    ctx.beginPath();
    ctx.moveTo(sx - 2.5 * z, sy - h - r * 0.5 - 2.5 * z);
    ctx.lineTo(sx + 2.5 * z, sy - h - r * 0.5 + 2.5 * z);
    ctx.stroke();
  }
}

export function drawHdDuel(ctx, ent, sx, sy, z, timeSec) {
  const k = ent.kind;
  const clash = Math.sin(timeSec * 18 + k.id) * 3 * z;
  // Angreifer links & Verteidiger rechts mit gekreuzten Schwertern
  ctx.fillStyle = "#d94141";
  ctx.fillRect(sx - 11 * z + clash * 0.4, sy - 13 * z, 6 * z, 11 * z);
  ctx.fillStyle = "#2f6fed";
  ctx.fillRect(sx + 5 * z - clash * 0.4, sy - 13 * z, 6 * z, 11 * z);
  // Gekreuzte Klingen + Funken
  ctx.strokeStyle = "#eef4fa";
  ctx.lineWidth = Math.max(1.5, 2 * z);
  ctx.beginPath();
  ctx.moveTo(sx - 5 * z, sy - 9 * z);
  ctx.lineTo(sx + 4 * z, sy - 17 * z + clash * 0.3);
  ctx.moveTo(sx + 5 * z, sy - 9 * z);
  ctx.lineTo(sx - 4 * z, sy - 17 * z - clash * 0.3);
  ctx.stroke();

  if (Math.abs(clash) > 1.8 * z) {
    ctx.fillStyle = "#ffe066";
    ctx.beginPath();
    ctx.arc(sx, sy - 14 * z, 3.5 * z, 0, Math.PI * 2);
    ctx.fill();
  }
  // Lebensbalken
  ctx.fillStyle = "#1a140d";
  ctx.fillRect(sx - 14 * z, sy - 23 * z, 12 * z, 3 * z);
  ctx.fillStyle = "#ff5c5c";
  ctx.fillRect(sx - 14 * z, sy - 23 * z, Math.max(0, (12 * z * k.attacker_hp) / 10), 3 * z);
  ctx.fillStyle = "#1a140d";
  ctx.fillRect(sx + 2 * z, sy - 23 * z, 12 * z, 3 * z);
  ctx.fillStyle = "#4cc9f0";
  ctx.fillRect(sx + 2 * z, sy - 23 * z, Math.max(0, (12 * z * k.defender_hp) / 10), 3 * z);
}

export function drawHdShip(ctx, ent, sx, sy, z, timeSec) {
  const k = ent.kind;
  const rock = Math.sin(timeSec * 3.2 + k.id) * 2.2 * z;
  ctx.save();
  ctx.translate(sx, sy + rock);
  // Bugwelle bei Fahrt
  if (k.sailing) {
    ctx.strokeStyle = "rgba(220, 245, 255, 0.55)";
    ctx.lineWidth = 1.6 * z;
    ctx.beginPath();
    ctx.arc(0, 7 * z, 16 * z, 0.2, Math.PI - 0.2);
    ctx.stroke();
  }
  // Rumpf
  ctx.fillStyle = "#6e4422";
  ctx.strokeStyle = "#2b190b";
  ctx.lineWidth = 1.4;
  ctx.beginPath();
  ctx.moveTo(-21 * z, 0);
  ctx.lineTo(21 * z, 0);
  ctx.lineTo(14 * z, 9 * z);
  ctx.lineTo(-14 * z, 9 * z);
  ctx.closePath();
  ctx.fill();
  ctx.stroke();
  // Mast & geblaehtes Segel mit Spielerstreifen
  ctx.strokeStyle = "#422710";
  ctx.lineWidth = 2.2 * z;
  ctx.beginPath();
  ctx.moveTo(0, 0);
  ctx.lineTo(0, -28 * z);
  ctx.stroke();

  ctx.fillStyle = "#f7eedb";
  ctx.beginPath();
  ctx.moveTo(0, -26 * z);
  ctx.quadraticCurveTo(18 * z, -16 * z, 15 * z, -4 * z);
  ctx.lineTo(0, -5 * z);
  ctx.closePath();
  ctx.fill();
  ctx.stroke();

  ctx.fillStyle = ent.color_hex || "#2f6fed";
  ctx.fillRect(1 * z, -17 * z, 12 * z, 4 * z);
  ctx.restore();
}
