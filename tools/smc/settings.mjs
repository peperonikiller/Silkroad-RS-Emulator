export const fields = [
    { key: "game.drop.experience", label: "EXP Rate", description: "مضاعف خبرة قتل الوحوش", default: 1, min: 0, max: 10000, step: "any" },
    { key: "game.drop.sp-experience", label: "SP Rate", description: "مضاعف خبرة الـ Skill Points من الوحوش", default: 1, min: 0, max: 10000, step: "any" },
    { key: "game.loot.rate", label: "Loot Rate", description: "مضاعف فرص الاختيار من جداول الـ Loot", default: 1, min: 0, max: 100, step: "any" },
    { key: "game.max-level", label: "Max Level", description: "سقف الترقية للشخصيات", default: 110, min: 1, max: 255, step: 1 },
    { key: "max-player-count", label: "Session Limit", description: "الحد الأقصى للجلسات والحجوزات", default: 10, min: 1, max: 65535, step: 1 },
    { key: "game.spawner.amount", label: "Monster Spawn Limit", description: "حد الوحوش لكل نقطة سباون عادية", default: 10, min: 0, max: 100, step: 1 },
    { key: "game.spawner.radius", label: "Spawn Radius", description: "نطاق السباون حول نقطة الظهور", default: 500, min: 1, max: 1920, step: "any" },
    { key: "game.unique-spawns-enabled", label: "Scheduled Uniques", description: "تشغيل المؤقتات التلقائية للوحوش الفريدة", default: true, boolean: true },
];

export function validateSettings({ overrides, zones }) {
    if (!overrides || typeof overrides !== "object" || Array.isArray(overrides)) {
        throw new Error("الإعدادات المرسلة غير صالحة.");
    }
    const cleanOverrides = {};
    for (const [key, value] of Object.entries(overrides)) {
        const field = fields.find((field) => field.key === key);
        if (!field) throw new Error("حقل إعداد غير معروف.");
        const valid = field.boolean
            ? typeof value === "boolean"
            : Number.isFinite(value) && value >= field.min && value <= field.max
                && (field.step === "any" || Number.isInteger(value));
        if (!valid) throw new Error("قيمة غير صالحة لـ " + field.label);
        cleanOverrides[key] = value;
    }

    if (!Array.isArray(zones) || zones.length > 64) throw new Error("الحد الأقصى 64 مجموعة مناطق.");
    const names = new Set();
    const cleanZones = zones.map((zone) => {
        const name = typeof zone?.name === "string" ? zone.name.trim() : "";
        if (!name || name.length > 60 || names.has(name.toLowerCase())) {
            throw new Error("اكتب اسمًا مختلفًا لكل مجموعة مناطق (60 حرفًا بحد أقصى).");
        }
        names.add(name.toLowerCase());
        if (!Array.isArray(zone.regions) || !zone.regions.length || zone.regions.length > 512
            || zone.regions.some((id) => !Number.isInteger(id) || id < 0 || id > 65535)
            || typeof zone.closed !== "boolean") {
            throw new Error("أدخل من 1 إلى 512 Region ID صحيحًا لكل مجموعة.");
        }
        return { name, regions: [...new Set(zone.regions)].sort((a, b) => a - b), closed: zone.closed };
    });
    return { overrides: cleanOverrides, zones: cleanZones };
}

export function agentOverlay(settings) {
    const overlay = {};
    for (const [key, value] of Object.entries(settings.overrides)) {
        const segments = key.split(".");
        const last = segments.pop();
        const parent = segments.reduce((node, segment) => node[segment] ??= {}, overlay);
        parent[last] = value;
    }
    if (settings.zones.length) {
        overlay.game ??= {};
        overlay.game["disabled-regions"] = [...new Set(
            settings.zones.filter((zone) => zone.closed).flatMap((zone) => zone.regions),
        )].sort((a, b) => a - b);
    }
    return overlay;
}
