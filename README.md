<a id="readme-top"></a>

<br />
<div align="center">

<h3 align="center">Single Threaded Windows Async Runtime</h3>

  <p align="center">
    This is a personal educational project (without the use of AI) aimed at getting myself used to programming complex projects in Rust.
    <br />
    <br />
    <br />
    <a href="https://github.com/mo-atef-dev/simple-web/blob/master/src/main.rs">View Demo</a>
    &middot;
    <a href="https://github.com/mo-atef-dev/simple-web/issues/new?labels=bug&template=bug-report---.md">Report Bug</a>
    &middot;
    <a href="https://github.com/mo-atef-dev/simple-web/issues/new?labels=enhancement&template=feature-request---.md">Request Feature</a>
  </p>
</div>



<!-- TABLE OF CONTENTS -->
<details>
  <summary>Table of Contents</summary>
  <ol>
    <li>
      <a href="#about-the-project">About The Project</a>
      <ul>
        <li><a href="#features">Features</a></li>
      </ul>
    </li>
    <li><a href="#architecture">Architecture</a></li>
    <li>
      <a href="#getting-started">Getting Started</a>
      <ul>
        <li><a href="#prerequisites">Prerequisites</a></li>
        <li><a href="#installation">Installation</a></li>
      </ul>
    </li>
    <li><a href="#Example">Example</a></li>
    <li><a href="#contact">Contact</a></li>
  </ol>
</details>



<!-- ABOUT THE PROJECT -->
## About The Project

This project is only for educational and demonstration purposes. It is a Rust async web server with a simple single threaded async runtime on Windows platform. I have experience in Windows programming in C/C++ and have heared about Rust years ago but never took the time to learn it. Sometime last year, I decided to finally give Rust a try and read the book. I enjoyed reading it and learning about the language, but I wanted to put what I have learned to the test in a challenging project to increase my Rust skills and experience the benefits (and drawbacks) of development in Rust.

I started the project a while ago but I kept intermittently developing it whenever I had time (which was unfortunetly not common). Currently I think it is in a good enough state to share, mainly for critiques, but to also serve as a very simple example for people interested in how async runtimes work in Rust.

I didn't use any LLM tools in the development of this project as the main goal was learning. Writing the code by hand, in my opinion, is better for learning the details of how the underlying systems work (the goal of the project is to learn a programming langauge anyway).

I am very open to any critiques or discussions/improvements regarding the code. Don't hesitate to <a href="#contact">contact</a> me.

### Features

* Single threaded
* TCP IO
* Timers
* Cancellation
* Dynamic task spawning

<p align="right">(<a href="#readme-top">back to top</a>)</p>

## Architecture

<div align="center">
    <picture>
        <source media="(prefers-color-scheme: dark)" srcset="images/architecture_dark.png">
        <img alt="Runtime architecture diagram" src="images/architecture_light.png">
    </picture>
</div>

The diagram is a simplified layerd structure of the runtime. The colored part (platform layer) abstracts async operations and event handling of the OS from the async runtime. This is the part that is platform dependant. Services include the glue that converts the platform async operations to Rust async system (Futures). Async IO module is the async runtime itself. It includes the (_humble_) scheduling and execution code.

### Built With

![Rust](https://img.shields.io/badge/Rust-000000?style=flat&logo=rust&logoColor=white)


<p align="right">(<a href="#readme-top">back to top</a>)</p>


<!-- GETTING STARTED -->
## Getting Started


### Prerequisites

You only need `cargo` installed on a Windows machine to run. You can install `cargo` from here: https://doc.rust-lang.org/cargo/getting-started/installation.html

### Installation

1. Clone the repo
   ```sh
   git clone https://github.com/mo-atef-dev/simple-web.git
   ```
2. Run using cargo (currently only on Windows)
   ```sh
   cargo build
   cargo run
   ```

<p align="right">(<a href="#readme-top">back to top</a>)</p>



<!-- USAGE EXAMPLES -->
## Example

`main.rs` has a simple example web server that serves the `index.html` file.

<p align="right">(<a href="#readme-top">back to top</a>)</p>

<!-- CONTACT -->
## Contact

Mohamed Atef - mohamedatef@infynitesoft.com

Project Link: [https://github.com/mo-atef-dev/simple-web](https://github.com/mo-atef-dev/simple-web)

<p align="right">(<a href="#readme-top">back to top</a>)</p>
