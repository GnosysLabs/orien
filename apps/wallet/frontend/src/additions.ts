// New desktop labels awaiting inclusion in the shared wallet dictionaries.
const keys = ['Available balance', 'Payment details', 'Search', 'Filter', 'Oldest first',
  'Newest first', 'Hourly payout', 'Network fee', 'Date', 'Apps', 'Order ID', 'Signature', 'All time', '30 days',
  'New message', 'Unread', 'Groups', 'Edited', 'Search messages', 'Public', 'Direct message'] as const;

const translations: Record<string, string[]> = {
  de: ['Verfügbares Guthaben','Zahlungsdetails','Suchen','Filter','Älteste zuerst','Neueste zuerst','Stündliche Auszahlung','Netzwerkgebühr','Datum','Apps','Auftrags-ID','Signatur','Gesamter Zeitraum','30 Tage','Neue Nachricht','Ungelesen','Gruppen','Bearbeitet','Nachrichten durchsuchen','Öffentlich','Direktnachricht'],
  es: ['Saldo disponible','Detalles del pago','Buscar','Filtrar','Más antiguos primero','Más recientes primero','Pago por hora','Comisión de red','Fecha','Apps','ID de orden','Firma','Todo el historial','30 días','Nuevo mensaje','Sin leer','Grupos','Editado','Buscar mensajes','Público','Mensaje directo'],
  fr: ['Solde disponible','Détails du paiement','Rechercher','Filtrer','Plus anciens en premier','Plus récents en premier','Versement horaire','Frais de réseau','Date','Applications','ID de l’ordre','Signature','Tout l’historique','30 jours','Nouveau message','Non lus','Groupes','Modifié','Rechercher des messages','Public','Message privé'],
  hi: ['उपलब्ध शेष','भुगतान का विवरण','खोजें','फ़िल्टर','पुराने पहले','नए पहले','प्रति घंटे भुगतान','नेटवर्क शुल्क','तारीख़','ऐप्स','ऑर्डर आईडी','हस्ताक्षर','सभी समय','30 दिन','नया संदेश','अपठित','समूह','संपादित','संदेश खोजें','सार्वजनिक','निजी संदेश'],
  id: ['Saldo tersedia','Detail pembayaran','Cari','Filter','Terlama dulu','Terbaru dulu','Pembayaran per jam','Biaya jaringan','Tanggal','Aplikasi','ID pesanan','Tanda tangan','Sepanjang waktu','30 hari','Pesan baru','Belum dibaca','Grup','Diedit','Cari pesan','Publik','Pesan langsung'],
  ja: ['利用可能残高','支払いの詳細','検索','絞り込み','古い順','新しい順','毎時の報酬','ネットワーク手数料','日付','アプリ','注文ID','署名','全期間','30日間','新規メッセージ','未読','グループ','編集済み','メッセージを検索','公開','ダイレクトメッセージ'],
  ko: ['사용 가능 잔액','결제 세부 정보','검색','필터','오래된순','최신순','시간당 지급액','네트워크 수수료','날짜','앱','주문 ID','서명','전체 기간','30일','새 메시지','읽지 않음','그룹','수정됨','메시지 검색','공개','다이렉트 메시지'],
  nl: ['Beschikbaar saldo','Betalingsgegevens','Zoeken','Filter','Oudste eerst','Nieuwste eerst','Uitbetaling per uur','Netwerkkosten','Datum','Apps','Order-ID','Handtekening','Altijd','30 dagen','Nieuw bericht','Ongelezen','Groepen','Bewerkt','Berichten zoeken','Openbaar','Privébericht'],
  pt: ['Saldo disponível','Detalhes do pagamento','Pesquisar','Filtrar','Mais antigos primeiro','Mais recentes primeiro','Pagamento por hora','Taxa de rede','Data','Apps','ID da ordem','Assinatura','Todo o período','30 dias','Nova mensagem','Não lidas','Grupos','Editado','Pesquisar mensagens','Público','Mensagem direta'],
  ru: ['Доступный баланс','Детали платежа','Поиск','Фильтр','Сначала старые','Сначала новые','Почасовая выплата','Комиссия сети','Дата','Приложения','ID ордера','Подпись','За всё время','30 дней','Новое сообщение','Непрочитанные','Группы','Изменено','Поиск сообщений','Общий чат','Личное сообщение'],
  tr: ['Kullanılabilir bakiye','Ödeme ayrıntıları','Ara','Filtre','Önce en eski','Önce en yeni','Saatlik ödeme','Ağ ücreti','Tarih','Uygulamalar','Emir kimliği','İmza','Tüm zamanlar','30 gün','Yeni mesaj','Okunmamış','Gruplar','Düzenlendi','Mesajlarda ara','Herkese açık','Özel mesaj'],
  vi: ['Số dư khả dụng','Chi tiết thanh toán','Tìm kiếm','Lọc','Cũ nhất trước','Mới nhất trước','Thanh toán theo giờ','Phí mạng','Ngày','Ứng dụng','Mã lệnh','Chữ ký','Mọi thời điểm','30 ngày','Tin nhắn mới','Chưa đọc','Nhóm','Đã sửa','Tìm tin nhắn','Công khai','Tin nhắn riêng'],
  zh: ['可用余额','付款详情','搜索','筛选','从旧到新','从新到旧','每小时结算','网络费用','日期','应用','订单编号','签名','全部时间','30 天','新消息','未读','群组','已编辑','搜索消息','公开','私信'],
  'zh-TW': ['可用餘額','付款詳情','搜尋','篩選','從舊到新','從新到舊','每小時結算','網路費用','日期','應用程式','訂單編號','簽章','全部時間','30 天','新訊息','未讀','群組','已編輯','搜尋訊息','公開','私訊'],
};

const startupLock: Record<string, string> = {
  de: 'Beim Start sperren', es: 'Bloquear al iniciar', fr: 'Verrouiller au démarrage',
  hi: 'शुरू होने पर लॉक करें', id: 'Kunci saat dibuka', ja: '起動時にロック', ko: '시작 시 잠금',
  nl: 'Vergrendelen bij opstarten', pt: 'Bloquear ao iniciar', ru: 'Блокировать при запуске',
  tr: 'Başlangıçta kilitle', vi: 'Khóa khi khởi động', zh: '启动时锁定', 'zh-TW': '啟動時鎖定',
};

const paymentActions: Record<string, [string, string, string]> = {
  de: ['Zahlung prüfen', 'Ausstehende Zahlung prüfen', 'Zahlung fortsetzen'],
  es: ['Revisar pago', 'Revisar pago pendiente', 'Reanudar pago'],
  fr: ['Vérifier le paiement', 'Vérifier le paiement en attente', 'Reprendre le paiement'],
  hi: ['भुगतान जाँचें', 'लंबित भुगतान जाँचें', 'भुगतान फिर से शुरू करें'],
  id: ['Tinjau pembayaran', 'Tinjau pembayaran tertunda', 'Lanjutkan pembayaran'],
  ja: ['支払いを確認', '保留中の支払いを確認', '支払いを再開'],
  ko: ['결제 검토', '대기 중인 결제 검토', '결제 재개'],
  nl: ['Betaling controleren', 'Openstaande betaling controleren', 'Betaling hervatten'],
  pt: ['Revisar pagamento', 'Revisar pagamento pendente', 'Retomar pagamento'],
  ru: ['Проверить платёж', 'Проверить ожидающий платёж', 'Продолжить платёж'],
  tr: ['Ödemeyi incele', 'Bekleyen ödemeyi incele', 'Ödemeye devam et'],
  vi: ['Kiểm tra thanh toán', 'Kiểm tra thanh toán đang chờ', 'Tiếp tục thanh toán'],
  zh: ['核对付款', '核对待处理的付款', '继续付款'],
  'zh-TW': ['核對付款', '核對待處理的付款', '繼續付款'],
};

const exchangeLabels: Record<string, [string, string, string]> = {
  de: ['Börsen', 'Unabhängige Börse', 'Soziales'],
  es: ['Casas de cambio', 'Casa de cambio independiente', 'Social'],
  fr: ['Plateformes d’échange', 'Plateforme indépendante', 'Social'],
  hi: ['एक्सचेंज', 'स्वतंत्र एक्सचेंज', 'सामाजिक'],
  id: ['Bursa', 'Bursa independen', 'Sosial'],
  ja: ['取引所', '独立した取引所', 'ソーシャル'],
  ko: ['거래소', '독립 거래소', '소셜'],
  nl: ['Beurzen', 'Onafhankelijke beurs', 'Sociaal'],
  pt: ['Corretoras', 'Corretora independente', 'Social'],
  ru: ['Биржи', 'Независимая биржа', 'Общение'],
  tr: ['Borsalar', 'Bağımsız borsa', 'Sosyal'],
  vi: ['Sàn giao dịch', 'Sàn giao dịch độc lập', 'Xã hội'],
  zh: ['交易所', '独立交易所', '社交'],
  'zh-TW': ['交易所', '獨立交易所', '社交'],
};

const searchOlder: Record<string, string> = {
  de: 'Ältere Nachrichten durchsuchen', es: 'Buscar en mensajes anteriores', fr: 'Rechercher dans les anciens messages',
  hi: 'पुराने संदेशों में खोजें', id: 'Cari di pesan lama', ja: '過去のメッセージを検索',
  ko: '이전 메시지 검색', nl: 'Oudere berichten doorzoeken', pt: 'Pesquisar em mensagens anteriores',
  ru: 'Искать в старых сообщениях', tr: 'Eski mesajlarda ara', vi: 'Tìm trong tin nhắn cũ',
  zh: '搜索更早的消息', 'zh-TW': '搜尋更早的訊息',
};

const jumpToNewest: Record<string, string> = {
  de: 'Zur neuesten springen', es: 'Ir a lo más reciente', fr: 'Aller au plus récent',
  hi: 'नवीनतम पर जाएँ', id: 'Lompat ke terbaru', ja: '最新へ移動',
  ko: '최신으로 이동', nl: 'Naar nieuwste springen', pt: 'Ir para o mais recente',
  ru: 'К новым сообщениям', tr: 'En yeniye git', vi: 'Chuyển đến mới nhất',
  zh: '跳到最新', 'zh-TW': '跳到最新',
};

const portfolio: Record<string, string> = {
  de: 'Portfolio', es: 'Cartera', fr: 'Portefeuille', hi: 'पोर्टफोलियो', id: 'Portofolio',
  ja: 'ポートフォリオ', ko: '포트폴리오', nl: 'Portefeuille', pt: 'Carteira', ru: 'Портфель',
  tr: 'Portföy', vi: 'Danh mục', zh: '资产组合', 'zh-TW': '資產組合',
};

const restoreAccount: Record<string, [string, string, string]> = {
  de: ['Kontonummer', 'Nimm 1, außer deine Sicherung nennt ein anderes Konto. Jede Nummer stellt eine andere Wallet wieder her. Gib deine 24 Wörter ein, wenn du danach gefragt wirst.', 'Gib eine ganze Zahl von 1 bis 4294967295 ein.'],
  es: ['Número de cuenta', 'Usa 1 salvo que tu copia de seguridad indique otra cuenta. Cada número restaura una billetera distinta. Introduce tus 24 palabras cuando se te pidan.', 'Introduce un número entero del 1 al 4294967295.'],
  fr: ['Numéro de compte', 'Utilisez 1, sauf si votre sauvegarde indique un autre compte. Chaque numéro restaure un portefeuille différent. Saisissez vos 24 mots quand ils vous sont demandés.', 'Saisissez un nombre entier de 1 à 4294967295.'],
  hi: ['खाता संख्या', 'जब तक आपके बैकअप में कोई दूसरा खाता न लिखा हो, 1 डालें। हर संख्या एक अलग वॉलेट वापस लाती है। पूछे जाने पर अपने 24 शब्द दर्ज करें।', '1 से 4294967295 तक कोई पूर्ण संख्या दर्ज करें।'],
  id: ['Nomor akun', 'Gunakan 1 kecuali cadangan Anda mencantumkan akun lain. Setiap nomor memulihkan dompet yang berbeda. Masukkan 24 kata Anda saat diminta.', 'Masukkan bilangan bulat dari 1 sampai 4294967295.'],
  ja: ['アカウント番号', 'バックアップに別のアカウントが書かれていなければ 1 を使ってください。番号ごとに別のウォレットが復元されます。求められたら 24 個の単語を入力してください。', '1 から 4294967295 までの整数を入力してください。'],
  ko: ['계정 번호', '백업에 다른 계정이 적혀 있지 않다면 1을 쓰세요. 번호마다 다른 지갑이 복원됩니다. 요청이 나오면 24개 단어를 입력하세요.', '1부터 4294967295까지의 정수를 입력하세요.'],
  nl: ['Accountnummer', 'Gebruik 1, tenzij je back-up een ander account noemt. Elk nummer herstelt een andere wallet. Voer je 24 woorden in wanneer daarom wordt gevraagd.', 'Voer een geheel getal van 1 tot en met 4294967295 in.'],
  pt: ['Número da conta', 'Use 1, a menos que seu backup indique outra conta. Cada número restaura uma carteira diferente. Digite suas 24 palavras quando for solicitado.', 'Digite um número inteiro de 1 a 4294967295.'],
  ru: ['Номер счёта', 'Укажите 1, если в резервной копии не указан другой счёт. Каждый номер восстанавливает другой кошелёк. Введите свои 24 слова, когда появится запрос.', 'Введите целое число от 1 до 4294967295.'],
  tr: ['Hesap numarası', 'Yedeğinizde başka bir hesap yazmıyorsa 1 kullanın. Her numara farklı bir cüzdanı geri yükler. İstendiğinde 24 kelimenizi girin.', '1 ile 4294967295 arasında bir tam sayı girin.'],
  vi: ['Số tài khoản', 'Dùng 1 trừ khi bản sao lưu của bạn ghi một tài khoản khác. Mỗi số khôi phục một ví khác nhau. Nhập 24 từ của bạn khi được yêu cầu.', 'Nhập một số nguyên từ 1 đến 4294967295.'],
  zh: ['账户编号', '除非备份里写明了其他账户，否则请填 1。每个编号会恢复不同的钱包。出现提示时，输入你的 24 个助记词。', '请输入 1 到 4294967295 之间的整数。'],
  'zh-TW': ['帳戶編號', '除非備份裡寫明了其他帳戶，否則請填 1。每個編號會還原不同的錢包。出現提示時，輸入你的 24 個助記詞。', '請輸入 1 到 4294967295 之間的整數。'],
};

export function additionalLabels(code: string) {
  const words = translations[code];
  if (!words) return {};
  if (words.length !== keys.length) throw new Error('Incomplete desktop labels for ' + code);
  const [exchanges, independent, social] = exchangeLabels[code]!;
  const [review, pending, resume] = paymentActions[code]!;
  const [account, accountHelp, accountRange] = restoreAccount[code]!;
  return {
    ...Object.fromEntries(keys.map((key, i) => [key, words[i]!])),
    'Lock on startup': startupLock[code]!,
    Portfolio: portfolio[code]!,
    'Jump to newest': jumpToNewest[code]!,
    'Search older messages': searchOlder[code]!,
    Exchanges: exchanges, 'Independent exchange': independent, Social: social,
    'Review payment': review, 'Review pending payment': pending, 'Resume payment': resume,
    'Account number': account,
    'Use 1 unless your backup lists another account. Each number restores a different wallet. Enter your 24 words when prompted.': accountHelp,
    'Enter a whole number from 1 to 4294967295.': accountRange,
  };
}
