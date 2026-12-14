use super::*;

pub(super) fn name(code: &str) -> &'static str {
    match code {
        "A01" => "실내 바닥",
        "A02" => "외벽",
        "A03" => "지붕",
        "A04" => "여닫이문",
        "A05" => "열쇠문",
        "A06" => "유리 미닫이문",
        "A07" => "투명 창",
        "A08" => "커튼",
        "A09" => "깨진 창과 파편",
        "A10" => "철망 울타리",
        "A11" => "낮은 담",
        "A12" => "육교 사다리",
        "A13" => "육교 상판",
        "A14" => "계단",
        "A15" => "지하실 덮개",
        "A16" => "차고 셔터",
        "A17" => "탈부착 가림판",
        "A18" => "임시 바닥",
        "F01" => "계산대",
        "F02" => "낮은 진열대",
        "F03" => "키 큰 선반",
        "F04" => "사물함",
        "F05" => "나무 상자",
        "F06" => "종이 상자",
        "F07" => "쓰레기통",
        "F08" => "작은 탁자",
        "F09" => "의자",
        "F10" => "간이침대",
        "F11" => "침대",
        "F12" => "옷장",
        "F13" => "책장",
        "F14" => "숨은 마루 수납칸",
        "F15" => "대형 가구",
        "F16" => "게시판",
        "F17" => "고정 간판",
        "W01" => "정수 판매대",
        "W02" => "세탁소 공용 탱크",
        "W03" => "개인 병",
        "W04" => "대형 운반통",
        "W05" => "싱크대",
        "W06" => "수위자",
        "W07" => "저지대 노면",
        "W08" => "배수기 제어반",
        "W09" => "차수문",
        "W10" => "물길",
        "W11" => "포구 그물망",
        "W12" => "빗물받이",
        "W13" => "정수 설비",
        "W14" => "연결관",
        "W15" => "옥상 물탱크",
        "W16" => "바닷물",
        "E01" => "충전 전지",
        "E02" => "거점등",
        "E03" => "손전등",
        "E04" => "가로등",
        "E05" => "휴대 라디오",
        "E06" => "마을 스피커",
        "E07" => "시계",
        "E08" => "분전반",
        "E09" => "발전 설비",
        "E10" => "충전대",
        "E11" => "안내 송신기",
        "E12" => "TV",
        "E13" => "승강기 호출판",
        "E14" => "태양 전지판",
        "K01" => "밀봉 간식",
        "K02" => "식재료",
        "K03" => "냉장고",
        "K04" => "냉동고",
        "K05" => "조리대",
        "K06" => "냄비",
        "K07" => "전기 조리기",
        "K08" => "건조 선반",
        "K09" => "보존병",
        "K10" => "세탁기",
        "K11" => "건조기",
        "K12" => "수건",
        "K13" => "샤워기",
        "K14" => "변기",
        "K15" => "청소 세트",
        "K16" => "퇴비통",
        "K17" => "연기",
        "I01" => "배낭",
        "I02" => "열쇠",
        "I03" => "종이지도",
        "I04" => "소형 전지",
        "I05" => "비옷",
        "I06" => "셔츠",
        "I07" => "장화",
        "I08" => "장갑",
        "I09" => "우산",
        "I10" => "휴대 처치팩",
        "I11" => "책",
        "I12" => "사진",
        "I13" => "빈 포대",
        "I14" => "침낭",
        "I15" => "동전",
        "I16" => "지면에 떨어진 휴대물",
        "C01" => "범용 작업대",
        "C02" => "정비 도구함",
        "C03" => "판재",
        "C04" => "천 조각",
        "C05" => "재봉대",
        "C06" => "설비용 부품 상자",
        "C07" => "이동식 수납대",
        "C08" => "급수소 표식",
        "C09" => "교환함",
        "C10" => "말뚝",
        "C11" => "색 표시판",
        "C12" => "점토",
        "C13" => "온실",
        "N01" => "수풀",
        "N02" => "가로수",
        "N03" => "빗물 웅덩이",
        "N04" => "채집 구역",
        "N05" => "씨앗 봉투",
        "N06" => "밭",
        "N07" => "잎채소",
        "N08" => "잡초",
        "N09" => "어장",
        "N10" => "목초",
        "N11" => "축사",
        "N12" => "먹이통",
        "N13" => "둥지",
        "N14" => "야생 흔적",
        "N15" => "눈",
        "V01" => "바퀴 달린 빨래 바구니",
        "V02" => "낡은 버스 차체",
        "V03" => "운반 수레",
        "V04" => "자전거",
        "V05" => "경차",
        "V06" => "차문",
        "V07" => "좌석",
        "V08" => "적재함",
        "V09" => "계기판",
        "V10" => "차량용 축전지",
        "V11" => "연료통",
        "V12" => "타이어",
        "V13" => "부두 계류대",
        "L01" => "보행 감염자",
        "L02" => "웅크린 감염자",
        "L03" => "문을 압박하는 감염자",
        "L04" => "유류품과 발견된 시신",
        "L05" => "빗소리",
        "L06" => "정전",
        "L07" => "배달 요청",
        "L08" => "닭",
        "L09" => "들짐승",
        "L10" => "물고기",
        "L11" => "이전 주민의 기록함",
        _ => "주변 물체",
    }
}
const PAPER: &str = "#F5EEDC";
const SLATE: &str = "#0D2331EF";
const GOLD: &str = "#FFBC62";
const AQUA: &str = "#88DED1";
const DIM: &str = "#BCD2D5";
const NONE: &str = "#00000000";

pub(crate) fn widgets(game: &Game) -> Vec<Widget> {
    let fallback = Settings::default();
    let cfg = game.survival.as_ref().unwrap_or(&fallback);
    let scenario = !cfg.district.is_empty();
    let mut rows = Vec::new();
    let mut w = |phase: &str,
                 key: &str,
                 x: f32,
                 y: f32,
                 width: f32,
                 height: f32,
                 size: f32,
                 fg: &str,
                 bg: &str,
                 action: &str| {
        rows.push(Widget {
            id: format!("survival.{}.{}", phase, rows.len()),
            phase: phase.into(),
            text: key.into(),
            rect: [x, y, width, height],
            font_size: size,
            color: fg.into(),
            background: bg.into(),
            action: action.into(),
        });
    };
    w("title", "", 0., 0., 1., 1., 14., PAPER, "#06172646", "");
    w(
        "title",
        "",
        0.04,
        0.10,
        0.39,
        0.80,
        18.,
        PAPER,
        "#0B202DF8",
        "",
    );
    w(
        "title",
        if scenario {
            &cfg.district
        } else {
            "R E N G I N E     /     SURVIVAL"
        },
        0.065,
        0.145,
        0.34,
        0.055,
        16.,
        AQUA,
        NONE,
        "",
    );
    w(
        "title",
        if !cfg.subtitle.is_empty() {
            &cfg.subtitle
        } else {
            "{title}"
        },
        0.055,
        0.223,
        0.36,
        0.105,
        if scenario { 46. } else { 30. },
        PAPER,
        NONE,
        "",
    );
    w(
        "title",
        &format!(
            "시작 {}    ·    결산 {}",
            clock(cfg.start_minute),
            clock(cfg.end_minute)
        ),
        0.06,
        0.338,
        0.35,
        0.05,
        17.,
        GOLD,
        NONE,
        "",
    );
    let desc = if scenario {
        format!(
            "다음 날 아침까지 마을에 식수 {} L를 남기세요.\n밤 8시가 되면 낮은 길이 물에 잠깁니다.",
            cfg.objective_ml as f32 / 1000.
        )
    } else {
        format!("식수 {} mL를 공용 탱크에 남기세요.", cfg.objective_ml)
    };
    w("title", &desc, 0.066, 0.416, 0.34, 0.11, 18., DIM, NONE, "");
    if scenario {
        for (index, (field, action)) in [
            ("@survival.seed", "world.seed"),
            ("@survival.role", "world.role"),
            ("@survival.water", "world.water"),
            ("@survival.level", "world.level"),
            ("@survival.crowd", "world.crowd"),
            ("초기화", "world.default"),
        ]
        .into_iter()
        .enumerate()
        {
            w(
                "title",
                field,
                0.461 + 0.088 * index as f32,
                0.91,
                0.082,
                0.058,
                14.,
                if index == 5 { GOLD } else { AQUA },
                "#132D3D",
                action,
            );
        }
    }
    w(
        "title",
        "첫날 생존 시작     ENTER",
        0.078,
        0.57,
        0.314,
        0.087,
        21.,
        "#152736",
        GOLD,
        "start",
    );
    if game.actors.iter().any(|a| kind(a) == "W15") {
        w(
            "title",
            "7일 급수",
            0.078,
            0.676,
            0.149,
            0.067,
            17.,
            PAPER,
            "#224453",
            "seven",
        );
    }
    w(
        "title",
        "무기한 생존",
        0.243,
        0.676,
        0.149,
        0.067,
        17.,
        PAPER,
        "#224453",
        "endless",
    );
    w(
        "title",
        "WASD 이동    ·    마우스 시선    ·    E 행동\nQ / C 회전    ·    Tab 가방    ·    F3 설정",
        0.06,
        0.772,
        0.35,
        0.09,
        15.,
        DIM,
        NONE,
        "",
    );

    w(
        "playing",
        "@survival.clock",
        0.024,
        0.035,
        0.197,
        0.065,
        19.,
        PAPER,
        SLATE,
        "",
    );
    w(
        "playing",
        "@survival.tide",
        0.228,
        0.035,
        0.214,
        0.065,
        16.,
        AQUA,
        SLATE,
        "",
    );
    w(
        "playing",
        "@survival.goal",
        0.682,
        0.035,
        0.294,
        0.065,
        17.,
        GOLD,
        SLATE,
        "journal",
    );
    w(
        "playing",
        "@survival.health",
        0.024,
        0.882,
        0.268,
        0.081,
        18.,
        PAPER,
        SLATE,
        "",
    );
    w(
        "playing",
        "@survival.hands",
        0.305,
        0.882,
        0.381,
        0.081,
        17.,
        AQUA,
        SLATE,
        "inventory",
    );
    w(
        "playing",
        "가방 Tab",
        0.699,
        0.882,
        0.09,
        0.081,
        16.,
        DIM,
        SLATE,
        "inventory",
    );
    w(
        "playing", "지도 M", 0.794, 0.882, 0.088, 0.081, 16., DIM, SLATE, "map",
    );
    w(
        "playing", "일지 J", 0.887, 0.882, 0.089, 0.081, 16., DIM, SLATE, "journal",
    );
    w(
        "playing",
        "@survival.prompt",
        0.315,
        0.68,
        0.37,
        0.066,
        18.,
        "#102735",
        GOLD,
        "interact",
    );
    w(
        "playing",
        "@survival.status",
        0.205,
        0.78,
        0.59,
        0.064,
        17.,
        PAPER,
        SLATE,
        "",
    );
    w(
        "playing",
        "@survival.panel",
        0.57,
        0.134,
        0.403,
        0.078,
        20.,
        "#122537",
        AQUA,
        "",
    );
    for i in 0..8 {
        w(
            "playing",
            &format!("@survival.line{i}"),
            0.57,
            0.215 + i as f32 * 0.063,
            0.403,
            0.062,
            16.,
            PAPER,
            SLATE,
            &format!("slot.{i}"),
        );
    }
    w(
        "playing",
        "@survival.keys",
        0.57,
        0.72,
        0.403,
        0.06,
        15.,
        AQUA,
        SLATE,
        "cancel",
    );
    w(
        "playing",
        "@survival.bag",
        0.028,
        0.134,
        0.318,
        0.078,
        20.,
        "#102735",
        GOLD,
        "",
    );
    w(
        "playing",
        "@survival.contents",
        0.028,
        0.213,
        0.318,
        0.506,
        16.,
        PAPER,
        SLATE,
        "",
    );
    w(
        "playing",
        "@survival.paused",
        0.27,
        0.38,
        0.46,
        0.20,
        25.,
        PAPER,
        "#102735F9",
        "pause",
    );
    for (phase, heading, color) in [("won", "급수 완료", AQUA), ("lost", "생존 기록", GOLD)]
    {
        w(phase, "", 0., 0., 1., 1., 12., PAPER, "#0B1F2C95", "");
        w(phase, "", 0.25, 0.22, 0.50, 0.56, 13., PAPER, SLATE, "");
        w(
            phase, heading, 0.265, 0.26, 0.47, 0.115, 39., color, NONE, "",
        );
        w(
            phase,
            "@survival.summary",
            0.26,
            0.40,
            0.48,
            0.16,
            20.,
            PAPER,
            NONE,
            "",
        );
        w(
            phase,
            "같은 조건     R",
            0.285,
            0.62,
            0.208,
            0.085,
            20.,
            "#132637",
            color,
            "retry",
        );
        w(
            phase,
            "새 시드로 시작",
            0.507,
            0.62,
            0.208,
            0.085,
            18.,
            PAPER,
            "#224453",
            "retry_seed",
        );
    }
    rows
}

pub(super) fn clock(m: u32) -> String {
    format!("{:02}:{:02}", (m / 60) % 24, m % 60)
}
impl State {
    pub(super) fn journal_pages(&self) -> Vec<String> {
        let mut notes = vec![format!(
            "불안 {:.0}    무료함 {:.0}",
            self.anxiety, self.boredom
        )];
        if self.settings.days != 1 {
            notes.push(format!(
                "{}   ·   {}",
                self.season_name(),
                self.sky_name(self.minute())
            ));
            notes.extend(self.inventory.load_forecast());
            notes.extend(self.inventory.food_report());
            if self.infection > 0. {
                notes.push("감염 완화   ·   청결 60 이상".into());
                notes.push("갈증 70·허기 80 미만에서 수면".into());
            }
        }
        if self.settings.days == 7 {
            notes.push("7일 안에 두 급수대에 식수 확보".into());
            notes.push(self.last_district_tank.map_or_else(
                || "구역 급수대 미확인".to_owned(),
                |(m, v)| format!("구역 {} mL   ·   {}일 {}", v, 1 + m / 1440, clock(m)),
            ));
            notes.push(
                if self.broadcast {
                    "급수 기록 송신 완료"
                } else {
                    "송신소에서 급수 기록 보내기"
                }
                .into(),
            );
        }
        if let Some(status) = self.condition.status() {
            notes.push(status);
        }
        notes.extend(self.notes.iter().cloned());
        for (code, name) in [
            ("fill", "급수"),
            ("pour", "배분"),
            ("repair", "수리"),
            ("craft", "제작"),
        ] {
            if let Some(count) = self.skills.get(code) {
                notes.push(format!("{name}   {count}회"));
            }
        }
        // Keep long forecasts readable at 150% text size. Use column
        // widths, not byte offsets, so Korean syllables are never split.
        let mut lines = Vec::new();
        for note in notes {
            for line in note.lines() {
                let mut row = String::new();
                let mut width = 0;
                for c in line.chars() {
                    let n = if c.is_ascii() { 1 } else { 2 };
                    if width + n > 30 {
                        lines.push(std::mem::take(&mut row));
                        width = 0;
                    }
                    row.push(c);
                    width += n;
                }
                if !row.is_empty() {
                    lines.push(row);
                }
            }
        }
        lines.chunks(10).map(|page| page.join("\n")).collect()
    }
    pub(super) fn labels(&self, sim: &Simulation, s: &mut Snapshot) {
        let mut label = |k: &str, v: String| {
            s.labels.insert(format!("@survival.{k}"), v);
        };
        if sim.state.phase == "title" {
            self.setup_labels(sim, &mut label);
        }
        label(
            "clock",
            format!(
                "{}일차     {}     {}",
                1 + self.minute() / 1440,
                clock(self.time()),
                if self.dark() { "밤" } else { "낮" }
            ),
        );
        label(
            "tide",
            if self.pump > 0 {
                format!("배수 {}분 남음", self.pump.div_ceil(60))
            } else if self.schedule {
                self.tide_table()
            } else if self.powered() {
                "세탁소   ·   물때표 확인".into()
            } else {
                "정전   ·   조명 F".into()
            },
        );
        let tank = self.last_tank.map_or("미확인".to_string(), |(m, v)| {
            format!("{:.2} L  ({})", v as f32 / 1000., clock(m))
        });
        label(
            "goal",
            if self.settings.days == 0 {
                "무기한 생존".into()
            } else {
                format!(
                    "급수 {:.1} L    /    {}",
                    self.settings.objective_ml as f32 / 1000.,
                    tank
                )
            },
        );
        label(
            "health",
            format!(
                "생명 {}    기력 {:.0}    갈증 {:.0}",
                sim.state.health, self.stamina, self.thirst
            ),
        );
        label(
            "hands",
            if let Some(id) = self.inventory.held_id() {
                format!(
                    "양손 운반   ·   {:.2} L        G 내려놓기",
                    self.inventory.water(id) as f32 / 1000.
                )
            } else {
                format!(
                    "빈손    /    허기 {:.0}    졸림 {:.0}    손전등 {} {}분",
                    self.hunger,
                    self.fatigue,
                    if self.flash { "켬" } else { "끔" },
                    self.battery.div_ceil(60)
                )
            },
        );
        if matches!(sim.state.phase.as_str(), "won" | "lost") {
            label(
                "summary",
                format!(
                    "{}\n{}일차 {}     식수 {:.2} L     생명 {}",
                    self.notice,
                    if self.settings.days != 0
                        && self.time() == self.settings.end_minute
                        && sim.state.health > 0
                    {
                        self.settings.days
                    } else {
                        1 + self.minute() / 1440
                    },
                    clock(self.time()),
                    self.tank(sim) as f32 / 1000.,
                    sim.state.health.max(0)
                ),
            );
        }
        if let Some(text) = self.drive_label() {
            label("hands", text);
        }
        if self.paused {
            label("paused", "일시 정지     ·     P 계속하기".into());
            return;
        }
        if let Some(j) = &self.job {
            let completed =
                (j.done * j.ticks + j.ticks - j.remaining) * 100 / (j.units * j.ticks).max(1);
            let status = if self.inventory.recipe_powered(&j.code) {
                "Esc 중단"
            } else {
                "전력 대기   Esc 중단"
            };
            label(
                "status",
                format!("{}    {}%     ·     {status}", j.label, completed),
            );
        } else if self.asleep > 0 {
            label(
                "status",
                format!("{}까지 수면 중   ·   Esc 기상", clock(self.asleep)),
            );
        } else {
            if self.panel == 0
                && let Some(id) = self.sight.targets.first()
                && let Some(opt) = self.choices(sim, id).first()
            {
                label(
                    "prompt",
                    format!("E   {}     ·     길게 눌러 더 보기", opt.label),
                );
            }
            if self.notice_until >= self.ticks && !self.notice.is_empty() {
                label("status", self.notice.clone());
            } else if self.ticks < 1200 && self.open.is_empty() {
                label(
                    "status",
                    "마우스로 시선을 돌려 방을 확인하세요   ·   E 행동".into(),
                );
            } else if self.ticks < 1200 && !self.settings.landmarks.is_empty() {
                label(
                    "status",
                    "동쪽 판매소에서 물통이나 빈 병을 찾으세요   ·   M 지도".into(),
                );
            } else if self.thirst >= 70. {
                label("status", "목이 마릅니다   ·   Tab에서 물을 마시세요".into());
            }
        }
        if self.panel == 0 {
            return;
        }
        let mut rows = vec![String::from(" "); 8];
        let (title, keys) = match self.panel {
            1 | 2 => {
                label("bag", "내 짐".into());
                label(
                    "contents",
                    self.inventory
                        .list()
                        .into_iter()
                        .take(13)
                        .collect::<Vec<_>>()
                        .join("\n"),
                );
                let list = self.menu(sim);
                let len = list.len();
                for (i, (id, choice)) in list
                    .into_iter()
                    .enumerate()
                    .skip(self.selected / 8 * 8)
                    .take(8)
                {
                    let target = if id.is_empty() {
                        ""
                    } else {
                        name(kind(sim.actor(&id)))
                    };
                    let selected = if self.selected == i { "▶  " } else { "" };
                    let sec = choice.ticks as f32 * choice.units as f32 / 60.;
                    rows[i % 8] = format!(
                        "{selected}{target}  {}   ·   {:.1}초  소음 {}",
                        choice.label, sec, choice.noise
                    );
                }
                let page = format!(
                    "{}    {}/{}",
                    if self.panel == 1 {
                        "가방"
                    } else {
                        "주변 행동"
                    },
                    1 + self.selected / 8,
                    len.max(1).div_ceil(8)
                );
                (page, "↑ ↓ 선택    Enter 확정    Esc 닫기")
            }
            4 => {
                for (row, text) in rows.iter_mut().zip(&self.settings.landmarks) {
                    row.clone_from(text);
                }
                let p = pos(sim.actor(&sim.player));
                label(
                    "bag",
                    if p.y > 3. {
                        "탐색 기록   ·   상층"
                    } else {
                        "탐색 기록   ·   지상"
                    }
                    .into(),
                );
                label("contents", self.survey(p));
                rows[6] = format!(
                    "내 위치    ({:.1}, {:.1})   /   시선 {:.0}°",
                    p.x, p.z, sim.state.yaw
                );
                rows[7] = format!(
                    "탐색 기록    {} m²",
                    self.memory
                        .floors
                        .values()
                        .map(|b| b.count_ones())
                        .sum::<u32>()
                        / 16
                );
                ("배부 지도   /   북쪽 −Z".into(), "M 또는 Esc 닫기")
            }
            _ => {
                let pages = self.journal_pages();
                let current = self.selected % pages.len();
                label(
                    "bag",
                    format!("생존 기록   {}/{}", current + 1, pages.len()),
                );
                label("contents", pages[current].clone());
                rows[0] = format!(
                    "{}까지 공동 탱크에 식수 {} mL",
                    clock(self.settings.end_minute),
                    self.settings.objective_ml
                );
                rows[1] = "동쪽 판매소에서 물통 또는 병을 찾으세요".into();
                rows[2] = "큰 통은 저지대로, 병은 육교로 운반합니다".into();
                rows[3] = if self.schedule {
                    self.tide_table()
                } else {
                    "세탁소 벽에서 물때표를 읽으세요".into()
                };
                rows[4] = format!(
                    "젖음 {:.0}   한기 {:.0}   감염 {:.0}   청결 {}",
                    self.wet,
                    self.cold,
                    self.infection,
                    self.inventory.hygiene()
                );
                rows[5] = format!(
                    "전지 잔량 {}    개인 식수 {} mL",
                    self.inventory.power(),
                    self.inventory.water("@personal")
                );
                rows[6] = "Ctrl 낮추기    Shift 달리기    Space 밀기".into();
                rows[7] = "마우스 우측 집중   ·   F 조명   ·   P 정지".into();
                ("생활 일지".into(), "↑ ↓ 기록 넘기기    J 또는 Esc 닫기")
            }
        };
        label("panel", title);
        for (i, row) in rows.into_iter().enumerate() {
            label(&format!("line{i}"), row);
        }
        label("keys", keys.into());
    }
    fn survey(&self, p: Vec3) -> String {
        // Aggregate explored cells only. There are no live actor or supply
        // queries here, so turning away cannot disclose movement on the map.
        let layer = i32::from(p.y > 3.);
        let mut map = [['·'; 19]; 11];
        let size = (self.settings.half_extent / 6.).ceil().max(2.) as i32;
        let col = |x: i32| x.div_euclid(size) - ((p.x.floor() as i32).div_euclid(size)) + 9;
        let row = |z: i32| z.div_euclid(size) - ((p.z.floor() as i32).div_euclid(size)) + 5;
        for (&key, &mask) in &self.memory.floors {
            let k = key - layer * 1_000_000;
            if !(0..512 * 512).contains(&k) || mask == 0 {
                continue;
            }
            let x = col((k / 512 - 256) * 2);
            let z = row((k % 512 - 256) * 2);
            if (0..19).contains(&x) && (0..11).contains(&z) {
                map[z as usize][x as usize] = '■';
            }
        }
        map[5][9] = '◆';
        let mut lines: Vec<String> = map
            .iter()
            .map(|r| {
                r.iter()
                    .map(|v| v.to_string())
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .collect();
        lines.push(format!("◆ 내 위치    ■ 탐색    한 칸 {size}m"));
        lines.join("\n")
    }
}
