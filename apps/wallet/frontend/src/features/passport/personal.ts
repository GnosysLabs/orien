// Existing local designs remain on this device until the owner chooses Save stamp.
export const shapes = ['Round', 'Arch', 'Postage', 'Hexagon', 'Rectangle', 'Octagon', 'Parallelogram'] as const;
export const pictures = [
  'Lighthouse', 'Owl', 'Rabbit', 'Mountains', 'Planet', 'Sailboat', 'Poppy',
  'Fox', 'Moon cat', 'Whale', 'Butterfly', 'Hot air balloon', 'Compass', 'Castle',
] as const;
export const inks = {
  Atlantic: '#125c62', Indigo: '#2c4486', Plum: '#693b7b', Bordeaux: '#932644',
  Vermilion: '#ac4028', Ochre: '#895412', Forest: '#396139', Graphite: '#303944',
};
export type Ink = keyof typeof inks;
export const colours = Object.keys(inks) as Ink[];
export type Design = {
  shape: typeof shapes[number];
  picture: typeof pictures[number];
  ink: Ink;
  motto: string;
  country: string;
};
export const initial: Design = {
  shape: 'Round', picture: 'Lighthouse', ink: 'Atlantic', motto: 'Follow the light', country: ''
};

// Two-letter region codes only. Never infer a country from device settings.
export const regionNames = (language: string) => new Intl.DisplayNames(language, { type: 'region', style: 'short' });
const codes = `AD AE AF AG AI AL AM AO AQ AR AS AT AU AW AX AZ
BA BB BD BE BF BG BH BI BJ BL BM BN BO BQ BR BS BT BV BW BY BZ
CA CC CD CF CG CH CI CK CL CM CN CO CR CU CV CW CX CY CZ DE DJ DK DM DO DZ
EC EE EG EH ER ES ET FI FJ FK FM FO FR GA GB GD GE GF GG GH GI GL GM GN GP GQ GR GS GT GU GW GY
HK HM HN HR HT HU ID IE IL IM IN IO IQ IR IS IT JE JM JO JP KE KG KH KI KM KN KP KR KW KY KZ
LA LB LC LI LK LR LS LT LU LV LY MA MC MD ME MF MG MH MK ML MM MN MO MP MQ MR MS MT MU MV MW MX MY MZ
NA NC NE NF NG NI NL NO NP NR NU NZ OM PA PE PF PG PH PK PL PM PN PR PS PT PW PY QA RE RO RS RU RW
SA SB SC SD SE SG SH SI SJ SK SL SM SN SO SR SS ST SV SX SY SZ TC TD TF TG TH TJ TK TL TM TN TO TR TT TV TW TZ
UA UG UM US UY UZ VA VC VE VG VI VN VU WF WS XK YE YT ZA ZM ZW`.split(/\s+/);
export function countryList(language: string) {
  const regions = regionNames(language);
  const sort = new Intl.Collator(language);
  return codes.map(code => ({ code, name: regions.of(code) || code }))
    .sort((a, b) => sort.compare(a.name, b.name));
}
// The printed seal stays identical for everyone.
export const countries = countryList('en');

function key(id: number) { return 'passport:personal:v1:' + id; }

export function validDesign(value: Design | null): value is Design {
  return !!value && shapes.includes(value.shape) && pictures.includes(value.picture) && colours.includes(value.ink)
    && typeof value.motto === 'string' && value.motto.length <= 24
    && (value.country === '' || codes.includes(value.country));
}

export function readDesign(id: number) {
  try {
    const stored = JSON.parse(localStorage.getItem(key(id)) ?? 'null');
    // Keep the rest of an older design intact without rewriting it until Save.
    if (stored?.shape === 'Oval') stored.shape = 'Arch';
    if (validDesign(stored)) return stored;
  } catch { /* Storage can be unavailable in a private preview. */ }
  return undefined;
}
