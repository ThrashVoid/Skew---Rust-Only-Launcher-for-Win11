//! What Settings leaves out: rows few people ever need. They keep their defaults (or what the settings file says), and are neither
//! drawn nor found by the search. A row is named by its title, the way the search and the links between pages name it.

use std::cell::RefCell;
use std::collections::HashSet;

use crate::i18n::Lang;

thread_local! {
    /// The titles as they are written in the language in use.
    static TITLES: RefCell<Option<(Lang, HashSet<&'static str>)>> = const { RefCell::new(None) };
}

/// Whether Settings leaves out the row with this (translated) title. The tests see every row: they tie each to its field.
pub fn left_out(title: &str) -> bool {
    !cfg!(test) && is_left_out(title)
}

fn is_left_out(title: &str) -> bool {
    let lang = crate::i18n::active();
    TITLES.with_borrow_mut(|t| {
        if t.as_ref().is_none_or(|(l, _)| *l != lang) {
            *t = Some((lang, LEFT_OUT.iter().map(|k| crate::i18n::t(k)).collect()));
        }
        t.as_ref().is_some_and(|(_, titles)| titles.contains(title))
    })
}

const LEFT_OUT: &[&str] = &[
    "Yerleşim yönü",
    "Skew Files'ı yeniden başlatmak açık pencereyi öne getirsin",
    "Ayarlar ve Geri Dönüşüm Kutusu yeni sekmede açılsın",
    "Kayıtlı oturumlar bu pencerede açılsın",
    "Yer imlerini yeni sekmede aç",
    "Kenar çubuğundakileri yeni sekmede aç",
    "Yeni sekme zaten açıksa ona geç",
    "Sekmenin simgesi ve adı ortada",
    "Sekmeye çift tıklayınca kapat",
    "Kullanılmayan sekmeleri kapat",
    "Pencere büyükken sekmeler ekranın üst kenarına kadar",
    "Geniş pencerelerde fare tekerleğiyle sekme değiştir",
    "Yeni sekmede adres çubuğuna yaz",
    "Ctrl+1–9 ile sekmeler arasında geç",
    "Ctrl+9 son sekmeye geçsin",
    "Sekmede klasörün yolu",
    "Sekmelerde terminal düğmesi",
    "Daraltılmış sekme sütunu",
    "\"Klasörde göster\" istekleri tek bölmede açılsın",
    "Çift bölme kapanınca kapanan bölme",
    "Çift bölmede her bölmenin Geri ve Yukarı düğmeleri",
    "Sekme başlığında iki klasör",
    "Sekmenin üzerine gelince öbür bölmenin klasörü",
    "Çift bölmede her bölmenin durum bilgisi",
    "Son kullanılanlarda Skew Files menüsü",
    "Aynı komut iki menüde de varsa klasik olanı göster",
    "Benzer komutlar satırın yanında düğme olarak",
    "Dönüştürme halkası",
    "Menüyü önceden hazırla",
    "Düzleştirme seçeneğini göster",
    "Boş klasörler için ayrı tema simgesi kullan",
    "Dosya adlarını türüne göre renklendir",
    "Sürüklenen yer imine yer açılsın",
    "Araç çubuğu Ana Sayfa'da da kalsın",
    "Diğer menüsünden gizlenenler",
    "Adres çubuğunda klasörlerin gerçek adları",
    "Adres çubuğunda ok yerine eğik çizgi",
    "Yol çubuğunda sürücüye tıklayınca sürücü listesini aç",
    "Ana sayfanın adı \"Bu bilgisayar\" olsun",
    "Sekme değiştirirken de geçiş oynat",
    "Dosya Gezgini'nin boyutları ve aralıkları",
    "Komut çubuğu yalnızca listenin üstünde",
    "Windows'un simgeleri: kenar çubuğunda ve sekmelerde",
    "Windows'un simgeleri: araç çubuğunda",
    "Windows'un simgeleri: menülerde",
    "İmleç çıkınca alt menüleri kapat",
    "Skew Files'ın kendi simgesi",
    "Durum çubuğunda toplam medya süresi",
    "Durum çubuğunda performans bilgisi",
    "Pencere başlığında \" - Skew Files\" gizle",
    "Kaydırma çubuğu hep görünsün",
    "Boyut sütununun birimi",
    "Son öğenin ötesine kaydır",
    "Son değişiklikler ısı haritası",
    "Isı haritası stili",
    "Isı haritası tarihi",
    "Izgarada adın altında boyut",
    "Döşemeler satırı doldurur",
    "Döşemeleri ortala",
    "Kısayol uzantılarını gizle",
    "Liste düzeninde de",
    "Videolarda oynat işareti",
    "Çok küçük resimlerin pikselleri keskin",
    "Küçük resim dosyaları gerçek boyutunda",
    "Yüklenirken Windows simgeleri",
    "…önizleme panelinde",
    "Küçük resimlerde uygulamanın simgesi",
    "Seslerin dalga biçimi",
    "Listenin başında üst klasör (..) satırı",
    "Dosyaları ada göre gizle",
    "Gizlenecek adlar",
    "Nokta ile başlayan dosyaları göster",
    "Önizlemede klasör içeriği",
    "Önizlemede iki dosyayı karşılaştır",
    "PDF dosyalarını Skew Files gösterir",
    "Pencere darken önizleme paneli",
    "Ses dosyaları kendiliğinden oynasın",
    "Klasör geçmişi",
    "Sürücü alanı sayıyla",
    "Boş alanı göster",
    "Güvenle çıkar düğmesi",
    "Ağ sürücüleri Ağ bölümünde",
    "Klasör geçmişine alınmayan klasörler",
    "Geri Dönüşüm Kutusu'nun yeri",
    "Projeler",
    "Dar kenar çubuğu üzerine gelince açılsın",
    "Son kullanılanlarda indirilen ve kopyalanan dosyalar",
    "Sürücüleri gruplara ayır",
    "Sütun görünümünü açılan klasörden başlat",
    "Boş yere tıklayınca sonraki sütunlar açık kalsın",
    "Sütun görünümünde klasör hiçbir şey seçilmeden açılsın",
    "Önce klasörler yalnızca ada göre sıralamada",
    "Klasörler sıralamayla birlikte döner",
    "Daraltılan grupları hatırla",
    "Son commit mesajı",
    "Commit yazarı",
    "Commit tarihi",
    "Commit kimliği",
    "Boş kalan genişliği Ad sütunu alsın",
    "Orta tuşa tıklayınca üst klasöre çık",
    "Ctrl+çift tıklamayla klasörü yeni sekmede aç",
    "Çift bölmede Ctrl+çift tıklamayla klasörü diğer bölmede aç",
    "Bu bilgisayar yerine Ana Sayfayı aç",
    "Satırın boş yerinden sürükleyince seçim kutusu çizilsin",
    "Ayrıntılar'da seçim kutusu yalnızca sütunların içinden başlasın",
    "Ayrıntılar'da yalnızca ad ve simge seçsin",
    "Yukarı çıkınca önceki klasörü seç",
    "Üzerine gelince seç",
    "Windows'un adlarda izin vermediği karakterleri düzelt",
    "F2 birden çok öğeyi yerinde yeniden adlandırır",
    "F2 ile birkaç öğe yeniden adlandırılırken adın tamamı seçili gelir",
    "Aynı adı alan öğelerin numarası",
    "Ad düzenlenirken ↑ ve ↓ komşu öğenin adına geçer",
    "Hızlı Geri Dönüşüm Kutusu",
    "Şifreli arşiv parolalarını oturum boyunca hatırla",
    "Çıkarılan dosyanın adı zaten varsa",
    "Arşivleri çift tıklayınca çıkar",
    "Yapıştırılan resmin biçimi",
    "Yeni kısayollara kısa ad",
    "Sürüklerken üzerinde bekletilen klasör açılsın",
    "Hızlı dosya işlemleri",
    "Kopyalamada disk türleri",
    "WSL'e kopyalarken indirme işaretini bırakma",
    "Ad çakışmasında öne çıkan yanıt",
    "Ad çakışmasını pencerenin ortasında sor",
    "Biten işlemleri temizle",
    "Uzun işlemler bitince ses çal",
    "Klasörlerde disk üzerindeki boyutu göster",
    "Tüm klasör boyutları için düğme",
    "Üzerine gelince klasör boyutlarını hesapla",
    "Üzerine gelince klasör içeriğini göster",
    "Klasör boyutu yalnızca istenince",
    "Klasör boyutlarını Everything'den al",
    "En küçük kopya dosya",
    "Windows'un kendi uygulamaları klasörü değil, yalnızca dosyayı açsın",
    "QuickLook program yolu",
    "Boşluk şunu açsın",
    "Bildirim alanında Skew Look simgesi",
    "Yeniden yükle düğmesi",
    "Dosya değişince yeniden yükle",
    "Açılınca pencereyi odakla",
    "Görev çubuğunda göster",
    "PDF kenarlığını gizle",
    "Skew Look hangi dosyaları önizlesin",
    "Önizlenmeyecek uzantılar",
    "Metin yazı tipi",
    "Ayar dosyasını düzenle",
    "Küçük resimleri diske de kaydet",
    "Diskteki küçük resim sınırı",
    "Betikler açık klasörleri okuyabilsin",
    "Durum çubuğunda \"Düzenleyicide aç\" düğmesi",
    "DOCX şablonu",
    "Git",
    // (a heading left with no row)
    "Disk kullanımı",
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_name_is_a_text_of_the_app() {
        for key in LEFT_OUT {
            assert!(*key == "Git" || crate::i18n_en::EN.iter().any(|(k, _)| k == key), "nothing is called {key}");
            assert!(is_left_out(crate::i18n::t(key)));
        }
        assert!(!is_left_out(crate::i18n::t("Tema")));
    }
}
