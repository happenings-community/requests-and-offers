import { DateTime } from 'luxon';

/**
 * Finding a time zone by the city someone lives in, or by its offset (#611).
 *
 * An IANA id names one city per zone, so most people do not find theirs in it: Montreal is
 * `America/Toronto`. Browsers also disagree on some ids (`Asia/Kolkata` or `Asia/Calcutta`), so
 * the cities below are listed under both ids where the two are known to differ.
 */

/** Well-known cities whose name is not in their zone's id. Add one when someone misses it. */
const CITIES: readonly (readonly [ids: readonly string[], cities: readonly string[]])[] = [
  [['America/Toronto'], ['Montreal', 'Ottawa', 'Quebec City']],
  [['America/Edmonton'], ['Calgary']],
  [['America/Vancouver'], ['Victoria']],
  [['America/New_York'], ['Boston', 'Washington', 'Philadelphia', 'Miami', 'Atlanta']],
  [['America/Chicago'], ['Houston', 'Dallas', 'Austin', 'Minneapolis', 'New Orleans']],
  [['America/Denver'], ['Salt Lake City', 'Albuquerque']],
  [['America/Los_Angeles'], ['San Francisco', 'Seattle', 'San Diego', 'Las Vegas', 'Portland']],
  [['America/Mexico_City'], ['Guadalajara', 'Puebla']],
  [['America/Sao_Paulo'], ['Rio de Janeiro', 'Brasilia']],
  [['Europe/London'], ['Manchester', 'Birmingham', 'Bristol', 'Edinburgh', 'Glasgow']],
  [['Europe/Paris'], ['Lyon', 'Marseille', 'Toulouse', 'Nantes', 'Lille']],
  [['Europe/Brussels'], ['Antwerp', 'Ghent']],
  [['Europe/Amsterdam'], ['Rotterdam', 'The Hague', 'Utrecht']],
  [['Europe/Berlin'], ['Munich', 'Hamburg', 'Frankfurt', 'Cologne']],
  [['Europe/Zurich'], ['Geneva', 'Basel', 'Bern', 'Lausanne']],
  [['Europe/Madrid'], ['Barcelona', 'Valencia', 'Seville']],
  [['Europe/Lisbon'], ['Porto']],
  [['Europe/Rome'], ['Milan', 'Naples', 'Turin']],
  [['Europe/Warsaw'], ['Krakow']],
  [['Europe/Stockholm'], ['Gothenburg']],
  [['Europe/Istanbul'], ['Ankara']],
  [['Europe/Moscow'], ['Saint Petersburg', 'St Petersburg']],
  [
    ['Europe/Kyiv', 'Europe/Kiev'],
    ['Kyiv', 'Kiev', 'Lviv', 'Odesa']
  ],
  [['Africa/Johannesburg'], ['Cape Town', 'Durban', 'Pretoria']],
  [['Africa/Lagos'], ['Abuja']],
  [['Africa/Casablanca'], ['Rabat', 'Marrakesh', 'Marrakech']],
  [['Asia/Dubai'], ['Abu Dhabi']],
  [['Asia/Karachi'], ['Lahore', 'Islamabad']],
  [
    ['Asia/Kolkata', 'Asia/Calcutta'],
    ['Kolkata', 'Mumbai', 'Delhi', 'New Delhi', 'Bangalore', 'Bengaluru', 'Chennai']
  ],
  [['Asia/Kathmandu', 'Asia/Katmandu'], ['Kathmandu']],
  [['Asia/Yangon', 'Asia/Rangoon'], ['Yangon']],
  [['America/Nuuk', 'America/Godthab'], ['Nuuk']],
  [
    ['Asia/Ho_Chi_Minh', 'Asia/Saigon'],
    ['Saigon', 'Ho Chi Minh City', 'Hanoi']
  ],
  [['Asia/Shanghai'], ['Beijing', 'Shenzhen', 'Guangzhou']],
  [['Asia/Tokyo'], ['Osaka', 'Kyoto', 'Yokohama']],
  [['Australia/Sydney'], ['Canberra']],
  [['Pacific/Auckland'], ['Wellington', 'Christchurch']]
];

export interface TimeZoneOption {
  /** The IANA id, which is what is stored. */
  readonly id: string;
  /** The id's own city first, then the others: "Toronto", "Montreal", … */
  readonly cities: readonly string[];
  /** Minutes from UTC today. */
  readonly offset: number;
  /** "UTC-05:00" */
  readonly offsetLabel: string;
}

/** Lower case, no accents, and an id's underscores read as spaces: "são_paulo" is "sao paulo". */
const plain = (text: string): string =>
  text
    .normalize('NFD')
    .replace(/\p{Diacritic}/gu, '')
    .replace(/_/g, ' ')
    .toLowerCase();

export function timeZoneOption(id: string, now: DateTime = DateTime.now()): TimeZoneOption {
  const own = (id.split('/').at(-1) ?? id).replace(/_/g, ' ');
  const others = CITIES.find(([ids]) => ids.includes(id))?.[1] ?? [];
  const local = now.setZone(id);
  return {
    id,
    cities: [own, ...others.filter((city) => city !== own)],
    offset: local.isValid ? local.offset : 0,
    offsetLabel: local.isValid ? `UTC${local.toFormat('ZZ')}` : ''
  };
}

/** Which of a zone's cities an option shows: its own, and the one searched for or the next. */
export function timeZoneLabel(option: TimeZoneOption, query = ''): string {
  const [own, ...others] = option.cities;
  const q = plain(query.trim());
  const other = (q && others.find((city) => plain(city).includes(q))) || others[0];
  return other ? `${own}, ${other}` : own;
}

/** A figure still being typed counts too: "UTC", "UTC-", "-05:" and "+5:3" each find something. */
const OFFSET = /^(?:utc|gmt)?\s*([+\-−])\s*(?:(\d{1,2})(?::?(\d{2})|:\d?)?)?$/i;
const BARE_UTC = /^(?:utc|gmt)$/i;

/**
 * The zones a search finds, best first: a name that starts with the search, then one that
 * contains it. "UTC-5", "-05:00" and "+5:30" search by offset instead. The list does not empty
 * while the figure is being typed: "UTC" alone keeps every zone, a sign alone that side of UTC,
 * and half a minute figure the whole hour. With no colon, figures that no zone
 * has are read as an hour and the start of its minutes: "-050" on its way to "-0500", and "+53"
 * on its way to "+530".
 */
export function searchTimeZones(
  options: readonly TimeZoneOption[],
  query: string
): readonly TimeZoneOption[] {
  const q = plain(query.trim());
  if (!q || BARE_UTC.test(q)) return options;

  const asked = OFFSET.exec(q);
  if (asked) {
    const sign = asked[1] === '+' ? 1 : -1;
    if (asked[2] === undefined) return options.filter((o) => o.offset * sign > 0);
    const at = (hours: string, minutes = '0') =>
      options.filter((o) => o.offset === sign * (Number(hours) * 60 + Number(minutes)));
    const exact = at(asked[2], asked[3]);
    const typing = /^\D*(\d{2})\d$/.exec(q) ?? /^\D*(\d)[0-5]$/.exec(q);
    return exact.length === 0 && typing ? at(typing[1]) : exact;
  }

  const starts: TimeZoneOption[] = [];
  const contains: TimeZoneOption[] = [];
  for (const option of options) {
    const id = plain(option.id);
    const names = option.cities.map(plain);
    if (id.startsWith(q) || id.includes('/' + q) || names.some((name) => name.startsWith(q)))
      starts.push(option);
    else if (id.includes(q) || names.some((name) => name.includes(q))) contains.push(option);
  }
  return [...starts, ...contains];
}
