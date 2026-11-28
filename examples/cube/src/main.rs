use cube::library::InMemoryLibrary;

fn main() -> iced::Result {
    cube::program(Box::new(InMemoryLibrary::sample())).run()
}
