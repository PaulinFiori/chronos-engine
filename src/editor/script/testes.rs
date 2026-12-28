use super::busca::*;
use super::texto::*;
use super::*;

#[cfg(test)]
mod basico {
    use super::*;

    #[test]
    fn enter_mantem_o_recuo_e_aumenta_depois_da_chave() {
        let mut texto = "fn a() {".to_string();
        assert_eq!(nova_linha(&mut texto, 8, 8), (13, 13));
        assert_eq!(texto, "fn a() {\n    ");
        assert_eq!(nova_linha(&mut texto, 13, 13), (18, 18));
        assert_eq!(texto, "fn a() {\n    \n    ");
    }

    #[test]
    fn comentar_indentar_e_desfazer_as_duas() {
        let original = "    é = 1;\n\n    b;\nfim";
        let mut texto = original.to_string();
        let (a, b) = mudar_linhas(&mut texto, 0, 19, Mudanca::Comentar);
        assert_eq!(texto, "    // é = 1;\n\n    // b;\nfim");
        mudar_linhas(&mut texto, a, b, Mudanca::Comentar);
        assert_eq!(texto, original);
        let (a, b) = mudar_linhas(&mut texto, 0, 19, Mudanca::Indentar);
        mudar_linhas(&mut texto, a, b, Mudanca::Desindentar);
        assert_eq!(texto, original);
    }

    #[test]
    fn posicoes_contam_caracteres_e_nao_bytes() {
        let texto = "// ação\nfn atualizar(obj, dt) {\n}\nfn ao_colidir(obj, o) {}";
        assert_eq!(linha_e_coluna(texto, 10), (2, 3));
        assert_eq!(inicio_da_linha(texto, 2), 8);
        assert_eq!(inicio_da_linha(texto, 99), 34);
        let nomes: Vec<_> = funcoes(texto);
        assert_eq!(nomes[0], ("atualizar".to_string(), 8));
        assert_eq!(nomes[1].0, "ao_colidir");
        assert_eq!(procurar(texto, "OBJ", 0), Some((21, 24)));
        assert_eq!(procurar(texto, "obj", 60), Some((21, 24)));
        assert_eq!(procurar(texto, "nada", 0), None);
    }

    #[test]
    fn salvar_grava_e_nao_passa_por_cima_de_mudanca_de_fora() {
        let pasta = std::env::temp_dir();
        let caminho = pasta.join(format!("chronos-editor-{}.rhai", std::process::id()));
        std::fs::write(&caminho, "a").unwrap();
        let mut editor = Editor::default();
        let mut console = Console::default();
        editor.abrir(&caminho).unwrap();
        editor.abertos[0].texto = "b".into();
        assert!(editor.salvar_tudo(&mut console));
        assert_eq!(std::fs::read_to_string(&caminho).unwrap(), "b");

        editor.abertos[0].texto = "meu".into();
        std::fs::write(&caminho, "de fora").unwrap();
        assert!(!editor.salvar_tudo(&mut console));
        assert_eq!(std::fs::read_to_string(&caminho).unwrap(), "de fora");
        assert!(editor.alterado());

        // Sem edições aqui, a versão de fora é relida.
        editor.abertos[0].texto = "b".into();
        editor.sincronizar();
        assert_eq!(editor.abertos[0].texto, "de fora");
        std::fs::remove_file(&caminho).unwrap();
        editor.sincronizar();
        assert!(editor.abertos.is_empty());
    }

    fn tecla(key: Key, modifiers: Modifiers) -> egui::Event {
        egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        }
    }

    /// O painel inteiro, sem janela, recebendo teclas como no editor.
    #[test]
    fn digitar_enter_tab_e_ir_para_linha_no_painel() {
        let pasta = std::env::temp_dir().join(format!("chronos-painel-{}", std::process::id()));
        std::fs::create_dir_all(&pasta).unwrap();
        let caminho = pasta.join("a.rhai");
        let linhas: String = (1..=200).map(|n| format!("// {n}\n")).collect();
        std::fs::write(&caminho, &linhas).unwrap();
        let projeto = Projeto {
            raiz: pasta.clone(),
        };
        let mut console = Console::default();
        let mut editor = Editor::default();
        editor.abrir(&caminho).unwrap();
        let ctx = egui::Context::default();
        let mut quadro = |editor: &mut Editor, mut eventos: Vec<egui::Event>| {
            let modifiers = eventos.iter().find_map(|e| match e {
                egui::Event::Key { modifiers, .. } => Some(*modifiers),
                _ => None,
            });
            let modifiers = modifiers.unwrap_or_default();
            eventos.insert(0, egui::Event::ModifiersChanged(modifiers));
            let entrada = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(800.0, 500.0),
                )),
                events: eventos,
                ..Default::default()
            };
            let mut saida = ctx.run_ui(entrada, |ui| {
                editor.desenhar(ui, &projeto, &mut console, &Contexto::default());
            });
            saida.textures_delta.clear();
        };
        let texto = |t: &str| vec![egui::Event::Text(t.into())];
        let sem = Modifiers::NONE;

        // Põe o cursor no começo e digita um bloco.
        editor.saltar = Some((0, 0));
        quadro(&mut editor, vec![]);
        quadro(&mut editor, texto("fn a() {"));
        quadro(&mut editor, vec![tecla(Key::Enter, sem)]);
        quadro(&mut editor, texto("x"));
        quadro(&mut editor, vec![tecla(Key::Enter, sem)]);
        quadro(&mut editor, vec![tecla(Key::Tab, sem)]);
        quadro(&mut editor, texto("y"));
        let inicio = "fn a() {\n    x\n        y";
        assert!(
            editor.abertos[0].texto.starts_with(inicio),
            "{:?}",
            &editor.abertos[0].texto[..40]
        );
        quadro(&mut editor, vec![tecla(Key::Tab, Modifiers::SHIFT)]);
        quadro(&mut editor, vec![tecla(Key::K, Modifiers::COMMAND)]);
        assert!(
            editor.abertos[0]
                .texto
                .starts_with("fn a() {\n    x\n    // y")
        );
        assert!(editor.alterado());

        // Ir para a linha 150 move o cursor e rola até lá.
        quadro(&mut editor, vec![tecla(Key::L, Modifiers::COMMAND)]);
        quadro(&mut editor, vec![]);
        quadro(&mut editor, texto("150"));
        quadro(&mut editor, vec![tecla(Key::Enter, sem)]);
        // A rolagem é animada.
        for _ in 0..60 {
            quadro(&mut editor, vec![]);
        }
        let documento = &editor.abertos[0];
        assert_eq!(documento.texto.matches('\n').count(), 202);
        let (_, cursor) = cursor_guardado(&ctx, &documento.caminho).unwrap();
        assert_eq!(linha_e_coluna(&documento.texto, cursor), (150, 1));
        let rolagem = ctx.data_mut(|d| d.get_temp::<f32>(egui::Id::new("rolagem_do_codigo")));
        assert!(rolagem.unwrap() > 1000.0, "{rolagem:?}");

        // Digitando no fim da tela, a rolagem acompanha.
        let fundo = rolagem.unwrap();
        editor.saltar = Some((0, 0));
        for _ in 0..60 {
            quadro(&mut editor, vec![]);
        }
        for _ in 0..40 {
            quadro(&mut editor, vec![tecla(Key::Enter, sem)]);
        }
        for _ in 0..60 {
            quadro(&mut editor, vec![]);
        }
        let desceu = ctx.data_mut(|d| d.get_temp::<f32>(egui::Id::new("rolagem_do_codigo")));
        assert!(
            desceu.unwrap() > 100.0 && desceu.unwrap() < fundo,
            "{desceu:?}"
        );
        editor.abertos[0].texto = "fn a".into();

        // Buscar seleciona o trecho.
        quadro(&mut editor, vec![tecla(Key::F, Modifiers::COMMAND)]);
        quadro(&mut editor, vec![]);
        let antes = editor.abertos[0].texto.clone();
        for letra in ["f", "n", " ", "a"] {
            quadro(&mut editor, texto(letra));
        }
        quadro(&mut editor, vec![tecla(Key::Enter, sem)]);
        quadro(&mut editor, vec![]);
        assert_eq!(editor.busca.as_deref(), Some("fn a"));
        assert_eq!(editor.abertos[0].texto, antes);
        assert_eq!(editor.achado, Some((caminho.clone(), 0, 4)));
        quadro(&mut editor, vec![tecla(Key::Escape, sem)]);
        quadro(&mut editor, vec![]);
        assert_eq!(editor.busca, None);
        std::fs::remove_dir_all(pasta).unwrap();
    }

    #[test]
    fn substituir_tudo_criar_funcao_e_passos_do_depurador() {
        let mut texto = "Vida = vida + VIDA".to_string();
        assert_eq!(substituir_tudo(&mut texto, "vida", "hp"), 3);
        assert_eq!(texto, "hp = hp + hp");

        let caminho = std::env::temp_dir().join(format!("chronos-ir-{}.rhai", std::process::id()));
        std::fs::write(&caminho, "fn a(obj) { obj }").unwrap();
        let mut editor = Editor::default();
        let parametros = ["outro".to_string()];
        editor
            .ir_para_funcao(&caminho, "b", Some(&parametros))
            .unwrap();
        editor
            .ir_para_funcao(&caminho, "b", Some(&parametros))
            .unwrap();
        assert_eq!(
            editor.abertos[0].texto,
            "fn a(obj) { obj }\n\nfn b(obj, outro) {\n    obj\n}\n"
        );

        let passo = |linha, nivel| crate::scripts::Instrucao {
            linha,
            nivel,
            variaveis: Vec::new(),
        };
        editor.parada = Some((
            Parada {
                arquivo: "x.rhai".into(),
                objeto: "A".into(),
                passos: vec![passo(1, 0), passo(5, 1), passo(2, 0)],
            },
            0,
        ));
        let em = |e: &Editor| e.parada.as_ref().unwrap().1;
        editor.andar(true, false);
        assert_eq!(em(&editor), 2);
        editor.andar(false, true);
        assert_eq!(em(&editor), 1);
        std::fs::remove_file(caminho).unwrap();
    }

    #[test]
    fn autocompletar_aceita_com_enter_no_painel() {
        let pasta = std::env::temp_dir().join(format!("chronos-comp-{}", std::process::id()));
        std::fs::create_dir_all(&pasta).unwrap();
        let caminho = pasta.join("a.rhai");
        std::fs::write(&caminho, "").unwrap();
        let projeto = Projeto {
            raiz: pasta.clone(),
        };
        let mut console = Console::default();
        let mut editor = Editor::default();
        editor.abrir(&caminho).unwrap();
        let ctx = egui::Context::default();
        let mut quadro = |editor: &mut Editor, eventos: Vec<egui::Event>| {
            let entrada = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(800.0, 500.0),
                )),
                events: eventos,
                ..Default::default()
            };
            let mut saida = ctx.run_ui(entrada, |ui| {
                editor.desenhar(ui, &projeto, &mut console, &Contexto::default());
            });
            saida.textures_delta.clear();
        };
        editor.saltar = Some((0, 0));
        quadro(&mut editor, vec![]);
        for letra in ["o", "b", "j", ".", "r", "o"] {
            quadro(&mut editor, vec![egui::Event::Text(letra.into())]);
        }
        assert!(editor.sugestoes.is_some());
        quadro(&mut editor, vec![tecla(Key::ArrowDown, Modifiers::NONE)]);
        quadro(&mut editor, vec![tecla(Key::Enter, Modifiers::NONE)]);
        quadro(&mut editor, vec![]);
        assert_eq!(editor.abertos[0].texto, "obj.rot_y");
        assert!(editor.sugestoes.is_none());
        std::fs::remove_dir_all(pasta).unwrap();
    }
}

#[cfg(test)]
mod testes_das_linhas {
    use super::*;

    #[test]
    fn mover_duplicar_e_apagar_linhas() {
        let original = "um\ndois\ntrês\nfim";
        let mut texto = original.to_string();
        // Cursor no meio de "dois".
        let (a, b, remapa) = operar_linhas(&mut texto, 4, 4, Operacao::Subir).unwrap();
        assert_eq!((texto.as_str(), a, b), ("dois\num\ntrês\nfim", 1, 1));
        assert_eq!((remapa.linha(2), remapa.linha(1)), (Some(1), Some(2)));
        assert!(operar_linhas(&mut texto, a, b, Operacao::Subir).is_none());
        operar_linhas(&mut texto, a, b, Operacao::Descer).unwrap();
        assert_eq!(texto, original);

        // Duas linhas selecionadas, até o começo da terceira.
        let (a, b, remapa) = operar_linhas(&mut texto, 0, 8, Operacao::Duplicar).unwrap();
        assert_eq!(texto, "um\ndois\num\ndois\ntrês\nfim");
        assert_eq!((a, b, remapa.linha(3)), (8, 15, Some(5)));
        let (cursor, _, remapa) = operar_linhas(&mut texto, a, b, Operacao::Apagar).unwrap();
        assert_eq!((texto.as_str(), cursor), ("um\ndois\ntrês\nfim", 8));
        assert_eq!((remapa.linha(3), remapa.linha(5)), (None, Some(3)));
        operar_linhas(&mut texto, 13, 13, Operacao::Apagar).unwrap();
        assert_eq!(texto, "um\ndois\ntrês");
    }

    #[test]
    fn buscar_nos_arquivos_respeita_o_que_nao_foi_salvo() {
        let raiz = std::env::temp_dir().join(format!("chronos-procura-{}", std::process::id()));
        std::fs::create_dir_all(raiz.join("scripts")).unwrap();
        let [a, b, c] = ["a", "b", "c"].map(|n| raiz.join(format!("scripts/{n}.rhai")));
        std::fs::write(&a, "vida").unwrap();
        std::fs::write(&b, "x\n  é Vida; vida").unwrap();
        std::fs::write(&c, "vida").unwrap();
        let projeto = Projeto { raiz: raiz.clone() };
        let mut console = Console::default();
        let mut editor = Editor::default();
        editor.abrir(&c).unwrap();
        editor.abrir(&a).unwrap();
        editor.abertos[1].texto = "vida nova vida".into();

        // É o que o MCP recebe: só o que ainda não está no disco.
        let mudados: Vec<_> = editor.nao_salvos().collect();
        assert_eq!(mudados, [(a.as_path(), "vida nova vida")]);

        let achados = editor.achar(&projeto, "vida");
        let onde: Vec<_> = achados
            .iter()
            .map(|a| (a.nome.as_str(), a.linha, a.coluna))
            .collect();
        assert_eq!(
            onde,
            [
                ("scripts/a.rhai", 1, 0),
                ("scripts/a.rhai", 1, 10),
                ("scripts/b.rhai", 2, 4),
                ("scripts/b.rhai", 2, 10),
                ("scripts/c.rhai", 1, 0),
            ]
        );

        let ctx = egui::Context::default();
        assert!(editor.substituir_nos_arquivos(&ctx, &projeto, &mut console, "vida", "hp"));
        let ler = |p: &Path| std::fs::read_to_string(p).unwrap();
        // O que tinha mudanças só muda no editor.
        assert_eq!(ler(&a), "vida");
        assert_eq!(editor.abertos[1].texto, "hp nova hp");
        assert!(editor.abertos[1].alterado());
        assert_eq!(ler(&b), "x\n  é hp; hp");
        assert_eq!(ler(&c), "hp");
        assert!(!editor.abertos[0].alterado());
        std::fs::remove_dir_all(raiz).unwrap();
    }

    /// Alt+setas e Ctrl+Shift+D no painel inteiro, e o Ctrl+Z que os desfaz.
    #[test]
    fn os_atalhos_de_linha_entram_no_desfazer() {
        let pasta = std::env::temp_dir().join(format!("chronos-linhas-{}", std::process::id()));
        std::fs::create_dir_all(&pasta).unwrap();
        let caminho = pasta.join("a.rhai");
        std::fs::write(&caminho, "um\ndois").unwrap();
        let projeto = Projeto {
            raiz: pasta.clone(),
        };
        let mut console = Console::default();
        let mut editor = Editor::default();
        editor.abrir(&caminho).unwrap();
        let ctx = egui::Context::default();
        let mut tempo = 0.0;
        let mut quadro = |editor: &mut Editor, tecla: Option<(Key, Modifiers)>| {
            tempo += 0.1;
            let modifiers = tecla.map_or(Modifiers::NONE, |t| t.1);
            let mut events = vec![egui::Event::ModifiersChanged(modifiers)];
            events.extend(tecla.map(|(key, modifiers)| egui::Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers,
            }));
            let entrada = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(800.0, 500.0),
                )),
                time: Some(tempo),
                events,
                ..Default::default()
            };
            let mut saida = ctx.run_ui(entrada, |ui| {
                editor.desenhar(ui, &projeto, &mut console, &Contexto::default());
            });
            saida.textures_delta.clear();
        };
        editor.saltar = Some((0, 0));
        quadro(&mut editor, None);
        quadro(&mut editor, None);
        editor.marcar_linha(1);
        let ctrl_shift = Modifiers::COMMAND | Modifiers::SHIFT;
        quadro(&mut editor, Some((Key::D, ctrl_shift)));
        assert_eq!(editor.abertos[0].texto, "um\num\ndois");
        quadro(&mut editor, Some((Key::ArrowDown, Modifiers::ALT)));
        assert_eq!(editor.abertos[0].texto, "um\ndois\num");
        quadro(&mut editor, Some((Key::Z, Modifiers::COMMAND)));
        assert_eq!(editor.abertos[0].texto, "um\num\ndois");
        quadro(&mut editor, Some((Key::Z, Modifiers::COMMAND)));
        assert_eq!(editor.abertos[0].texto, "um\ndois");
        quadro(&mut editor, Some((Key::K, ctrl_shift)));
        assert_eq!(editor.abertos[0].texto, "dois");
        assert!(editor.marcadores[&caminho].is_empty());

        // Dobrar: as setas pulam o bloco, e saltar para dentro o abre.
        editor.abertos[0].texto = "fn a() {\n    um\n    dois\n}\nfim".into();
        editor.saltar = Some((0, 0));
        quadro(&mut editor, None);
        quadro(&mut editor, Some((Key::OpenBracket, ctrl_shift)));
        assert!(editor.dobras[&caminho].contains(&1));
        let linha = |editor: &Editor| {
            let cursor = cursor_guardado(&ctx, &caminho).unwrap().1;
            linha_e_coluna(&editor.abertos[0].texto, cursor).0
        };
        quadro(&mut editor, Some((Key::ArrowDown, Modifiers::NONE)));
        assert_eq!(linha(&editor), 4);
        quadro(&mut editor, Some((Key::ArrowUp, Modifiers::NONE)));
        assert_eq!(linha(&editor), 1);
        assert!(editor.dobras[&caminho].contains(&1));
        let dois = inicio_da_linha(&editor.abertos[0].texto, 3);
        editor.saltar = Some((dois, dois));
        quadro(&mut editor, None);
        assert_eq!(linha(&editor), 3);
        assert!(editor.dobras[&caminho].is_empty());
        std::fs::remove_dir_all(pasta).unwrap();
    }
}
