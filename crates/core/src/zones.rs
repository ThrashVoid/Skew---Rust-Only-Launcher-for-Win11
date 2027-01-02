//! Which time zone a city is in, by the name Windows has for the zone.

/// Cities by their usual names, in lower case. A zone stands once for each group of cities.
const ZONES: [(&str, &str); 62] = [
    ("Hawaiian Standard Time", "honolulu,hawaii"),
    ("Alaskan Standard Time", "anchorage,alaska"),
    ("Pacific Standard Time", "los angeles,san francisco,seattle,vancouver,las vegas,san diego,portland,la"),
    ("US Mountain Standard Time", "phoenix"),
    ("Mountain Standard Time", "denver,calgary,edmonton,salt lake city"),
    ("Central Standard Time", "chicago,dallas,houston,austin,winnipeg,new orleans"),
    ("Central Standard Time (Mexico)", "mexico city,ciudad de méxico,guadalajara,monterrey"),
    ("Eastern Standard Time", "new york,nyc,toronto,boston,miami,washington,atlanta,philadelphia,montreal,montréal,ottawa,detroit"),
    ("Cuba Standard Time", "havana,la habana"),
    ("SA Pacific Standard Time", "bogota,bogotá,lima,quito,panama"),
    ("Venezuela Standard Time", "caracas"),
    ("Atlantic Standard Time", "halifax"),
    ("SA Western Standard Time", "la paz,santo domingo,san juan"),
    ("Pacific SA Standard Time", "santiago"),
    ("Argentina Standard Time", "buenos aires"),
    ("E. South America Standard Time", "sao paulo,são paulo,rio de janeiro,rio,brasilia,brasília"),
    ("Montevideo Standard Time", "montevideo"),
    ("Azores Standard Time", "azores,ponta delgada"),
    ("Greenwich Standard Time", "reykjavik,reykjavík,accra,dakar,abidjan"),
    ("GMT Standard Time", "london,dublin,lisbon,lisboa,edinburgh,manchester"),
    ("Morocco Standard Time", "casablanca,rabat,marrakesh"),
    ("W. Europe Standard Time", "berlin,rome,roma,vienna,wien,zurich,zürich,amsterdam,stockholm,oslo,munich,münchen,hamburg,frankfurt,cologne,köln,milan,milano,bern,geneva"),
    ("Romance Standard Time", "paris,madrid,brussels,bruxelles,copenhagen,københavn,barcelona,lyon,marseille,valencia"),
    ("Central Europe Standard Time", "prague,praha,budapest,belgrade,bratislava,ljubljana"),
    ("Central European Standard Time", "warsaw,warszawa,zagreb,sarajevo,krakow,kraków"),
    ("W. Central Africa Standard Time", "lagos,algiers,tunis,kinshasa"),
    ("GTB Standard Time", "athens,bucharest"),
    ("FLE Standard Time", "helsinki,kyiv,kiev,riga,tallinn,vilnius,sofia"),
    ("Middle East Standard Time", "beirut"),
    ("Egypt Standard Time", "cairo"),
    ("Israel Standard Time", "jerusalem,tel aviv"),
    ("South Africa Standard Time", "johannesburg,cape town,pretoria,harare"),
    ("Turkey Standard Time", "istanbul,ankara,izmir"),
    ("Russian Standard Time", "moscow,москва,saint petersburg,санкт-петербург"),
    ("Arab Standard Time", "riyadh,kuwait,doha,jeddah,mecca"),
    ("Arabic Standard Time", "baghdad"),
    ("E. Africa Standard Time", "nairobi,addis ababa,kampala"),
    ("Iran Standard Time", "tehran"),
    ("Arabian Standard Time", "dubai,abu dhabi,muscat"),
    ("Azerbaijan Standard Time", "baku"),
    ("Georgian Standard Time", "tbilisi"),
    ("Afghanistan Standard Time", "kabul"),
    ("West Asia Standard Time", "tashkent"),
    ("Pakistan Standard Time", "karachi,lahore,islamabad"),
    ("Ekaterinburg Standard Time", "yekaterinburg,екатеринбург"),
    ("India Standard Time", "delhi,new delhi,mumbai,bangalore,bengaluru,chennai,hyderabad,kolkata,pune,ahmedabad,vijayawada,amaravati,india"),
    ("Sri Lanka Standard Time", "colombo"),
    ("Nepal Standard Time", "kathmandu"),
    ("Bangladesh Standard Time", "dhaka"),
    ("Myanmar Standard Time", "yangon"),
    ("SE Asia Standard Time", "bangkok,jakarta,hanoi,hà nội,ho chi minh city,saigon"),
    ("China Standard Time", "beijing,shanghai,hong kong,shenzhen,guangzhou,北京,上海,香港"),
    ("Taipei Standard Time", "taipei,台北,臺北"),
    ("Singapore Standard Time", "singapore,kuala lumpur,manila"),
    ("W. Australia Standard Time", "perth"),
    ("Tokyo Standard Time", "tokyo,osaka,kyoto,東京,大阪,京都"),
    ("Korea Standard Time", "seoul,busan,서울,부산"),
    ("Cen. Australia Standard Time", "adelaide"),
    ("E. Australia Standard Time", "brisbane"),
    ("AUS Eastern Standard Time", "sydney,melbourne,canberra"),
    ("New Zealand Standard Time", "auckland,wellington"),
    ("UTC", "utc,gmt"),
];

pub fn zone(city: &str) -> Option<&'static str> {
    let city = city.trim().to_lowercase();
    ZONES.iter().find(|z| z.1.split(',').any(|c| c == city)).map(|z| z.0)
}
/// The cities somebody has written down, with commas between them.
pub fn cities(text: &str) -> impl Iterator<Item = &str> {
    text.split([',', ';', '\n', '、', '，']).map(str::trim).filter(|c| !c.is_empty())
}

/// Which apps somebody means by `firefox, word`: the same name, else one that begins with it, else one that has it
/// somewhere. The flag marks those that nobody looks for, which are only taken by their full name.
pub fn named(text: &str, all: &[(&str, bool)]) -> Vec<usize> {
    let mut out = vec![];
    for want in cities(text).map(str::to_lowercase) {
        let find = |fits: &dyn Fn(&str) -> bool, extra: bool| all.iter().position(|a| a.1 <= extra && fits(&a.0.to_lowercase()));
        let hit = find(&|n| n == want, true).or_else(|| find(&|n| n.starts_with(&want), false)).or_else(|| find(&|n| n.contains(&want), false));
        out.extend(hit.filter(|i| !out.contains(i)));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_city_is_in_one_zone() {
        let all: Vec<_> = ZONES.iter().flat_map(|z| z.1.split(',')).collect();
        for c in &all {
            assert_eq!(all.iter().filter(|o| *o == c).count(), 1, "{c}");
            assert_eq!(c.trim().to_lowercase(), *c);
        }
        assert_eq!(zone(" New York "), Some("Eastern Standard Time"));
        assert_eq!(zone("東京"), Some("Tokyo Standard Time"));
        assert_eq!(zone("Atlantis"), None);
        assert_eq!(cities("London, Tokyo,, ").collect::<Vec<_>>(), ["London", "Tokyo"]);
    }
    #[test]
    fn apps_are_found_by_what_people_call_them() {
        let all = [("Uninstall Firefox", true), ("Firefox Private Browsing", false), ("Firefox", false), ("Microsoft Word", false), ("WordPad", true)];
        assert_eq!(named("firefox, word, word, nothing", &all), [2, 3]);
        assert_eq!(named("wordpad", &all), [4]);
    }
}
