// Every form the test macro accepts compiles: fixtures, `app` and `config`, an inline matrix
// with `exclude` and `pairwise`, a suite, a named matrix and a mounted component.

use icedwright::matrix::{Locale, Size, Theme};
use icedwright::units::ScaleFactor;
use icedwright::{
    Environment, Fixture, FixtureError, Harness, HarnessConfig, Mount, Seed, TempDir, TestProgram,
};

#[derive(Debug, Clone)]
enum Message {
    Tick,
}

struct Api;

impl Fixture for Api {
    type Deps = (TempDir,);

    fn setup(_: (&TempDir,), _: &Environment) -> Result<Self, FixtureError> {
        Ok(Api)
    }
}

fn update(count: &mut u32, Message::Tick: Message) {
    *count += 1;
}

fn view(count: &u32) -> iced::Element<'_, Message> {
    iced::widget::text(count.to_string()).into()
}

fn launch(
    _: &Api,
    _: &Environment,
) -> iced::Application<
    impl iced::Program<State = u32, Message = Message, Theme = iced::Theme> + use<>,
> {
    iced::application(u32::default, update, view)
}

fn configure<P: TestProgram>(config: HarnessConfig<P>) -> HarnessConfig<P> {
    config
}

#[icedwright::test(app = launch, config = configure, matrix(
    sizes(Size::Phone, Size::Custom(1024, 700)),
    themes(Theme::Light, Theme::Dark),
    scales(ScaleFactor::ONE, ScaleFactor::new(1.75)),
    locales(Locale::EN_GB, "pt-BR"),
    exclude(Size::Phone, ScaleFactor::new(1.75)),
    pairwise,
))]
fn everything(
    ui: &mut Harness<impl TestProgram<State = u32, Message = Message>>,
    seed: Seed,
    dir: &TempDir,
) -> icedwright::Result {
    let _ = (ui.state(), seed, dir.path());
    Ok(())
}

icedwright::matrix! {
    pub phones = sizes(Size::Phone, Size::Tablet)
}

#[icedwright::suite(app = launch)]
mod ui {
    use super::*;

    #[icedwright::test(matrix = phones)]
    fn named(ui: &mut Harness<impl TestProgram<State = u32, Message = Message>>) {
        let _ = ui.state();
    }
}

#[icedwright::test(matrix(themes(Theme::Light, Theme::Dark)))]
fn mounted(env: &Environment) -> icedwright::Result {
    let mounted = Mount::new(1_u32, view)?
        .on_message(|count, _: &Message| *count += 1)
        .with_config(env.apply(HarnessConfig::default()))?;
    mounted.into_harness().finish()
}

fn main() {}
