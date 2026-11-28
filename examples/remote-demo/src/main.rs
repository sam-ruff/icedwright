fn main() -> iced::Result {
    let app = remote_demo::program();
    #[cfg(feature = "remote")]
    return icedwright_probe::remote::attach(app)
        .resolvable::<remote_demo::Load>()
        .run()
        .map_err(iced::Error::from);
    #[cfg(not(feature = "remote"))]
    app.run()
}
