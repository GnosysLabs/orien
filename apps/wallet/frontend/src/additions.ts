// New desktop labels awaiting inclusion in the shared wallet dictionaries.
const keys = ['Available balance', 'Payment details', 'Search', 'Filter', 'Oldest first',
  'Newest first', 'Hourly payout', 'Network fee', 'Date', 'Apps'] as const;

const translations: Record<string, string[]> = {
  de: ['Verfügbares Guthaben','Zahlungsdetails','Suchen','Filter','Älteste zuerst','Neueste zuerst','Stündliche Auszahlung','Netzwerkgebühr','Datum','Apps'],
  es: ['Saldo disponible','Detalles del pago','Buscar','Filtrar','Más antiguos primero','Más recientes primero','Pago por hora','Comisión de red','Fecha','Apps'],
  fr: ['Solde disponible','Détails du paiement','Rechercher','Filtrer','Plus anciens en premier','Plus récents en premier','Versement horaire','Frais de réseau','Date','Applications'],
  hi: ['उपलब्ध शेष','भुगतान का विवरण','खोजें','फ़िल्टर','पुराने पहले','नए पहले','प्रति घंटे भुगतान','नेटवर्क शुल्क','तारीख़','ऐप्स'],
  id: ['Saldo tersedia','Detail pembayaran','Cari','Filter','Terlama dulu','Terbaru dulu','Pembayaran per jam','Biaya jaringan','Tanggal','Aplikasi'],
  ja: ['利用可能残高','支払いの詳細','検索','絞り込み','古い順','新しい順','毎時の報酬','ネットワーク手数料','日付','アプリ'],
  ko: ['사용 가능 잔액','결제 세부 정보','검색','필터','오래된순','최신순','시간당 지급액','네트워크 수수료','날짜','앱'],
  nl: ['Beschikbaar saldo','Betalingsgegevens','Zoeken','Filter','Oudste eerst','Nieuwste eerst','Uitbetaling per uur','Netwerkkosten','Datum','Apps'],
  pt: ['Saldo disponível','Detalhes do pagamento','Pesquisar','Filtrar','Mais antigos primeiro','Mais recentes primeiro','Pagamento por hora','Taxa de rede','Data','Apps'],
  ru: ['Доступный баланс','Детали платежа','Поиск','Фильтр','Сначала старые','Сначала новые','Почасовая выплата','Комиссия сети','Дата','Приложения'],
  tr: ['Kullanılabilir bakiye','Ödeme ayrıntıları','Ara','Filtre','Önce en eski','Önce en yeni','Saatlik ödeme','Ağ ücreti','Tarih','Uygulamalar'],
  vi: ['Số dư khả dụng','Chi tiết thanh toán','Tìm kiếm','Lọc','Cũ nhất trước','Mới nhất trước','Thanh toán theo giờ','Phí mạng','Ngày','Ứng dụng'],
  zh: ['可用余额','付款详情','搜索','筛选','从旧到新','从新到旧','每小时结算','网络费用','日期','应用'],
  'zh-TW': ['可用餘額','付款詳情','搜尋','篩選','從舊到新','從新到舊','每小時結算','網路費用','日期','應用程式'],
};

export function additionalLabels(code: string) {
  const words = translations[code];
  if (!words) return {};
  if (words.length !== keys.length) throw new Error('Incomplete desktop labels for ' + code);
  return Object.fromEntries(keys.map((key, i) => [key, words[i]!]));
}
