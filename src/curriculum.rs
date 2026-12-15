//! Original, offline lessons. Courses exist independently of problem catalogues.
use serde::Deserialize;
use std::{collections::HashMap, sync::LazyLock};

#[derive(Deserialize)]
pub struct Course {
    pub id: String,
    pub unit: String,
    pub title: String,
    pub prerequisites: Vec<String>,
    pub goal: String,
    pub concept: String,
    pub trace: String,
    pub code: String,
    pub output: String,
    pub boundary: String,
    pub exercise: String,
    pub answer: String,
    #[serde(default)]
    pub practice: Vec<String>,
}
pub static COURSES: LazyLock<Vec<Course>> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../assets/curriculum.json")).expect("valid original courses")
});

static JAVA_EXPERIMENTS: LazyLock<HashMap<String, String>> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../assets/curriculum-java.json"))
        .expect("valid Java course experiments")
});

pub const CODE_HEADING: &str = "代码实验";
pub const CODE_SECTION_INDEX: usize = 4;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CodeLanguage {
    Go,
    Java,
}

pub fn code_language(route: &str) -> CodeLanguage {
    if route.split(':').skip(2).any(|part| part == "java") {
        CodeLanguage::Java
    } else {
        CodeLanguage::Go
    }
}

pub fn course_route(id: &str, language: CodeLanguage, answers: bool) -> String {
    let lang = if language == CodeLanguage::Java {
        ":java"
    } else {
        ""
    };
    let suffix = if answers { ":answers" } else { "" };
    format!("@course:{id}{lang}{suffix}")
}

fn course_link(id: &str, language: CodeLanguage, answers: bool) -> String {
    let host = if answers { "course-answer" } else { "course" };
    let lang = if language == CodeLanguage::Java {
        "java"
    } else {
        "go"
    };
    format!("leetdesk://{host}/{id}?lang={lang}")
}

pub fn selected(route: &str) -> Option<&'static Course> {
    let id = route.strip_prefix("@course:")?.split(':').next()?;
    COURSES.iter().find(|course| course.id == id)
}

pub fn route_for_link(value: &str) -> Option<String> {
    route_for_link_from(value, "")
}

pub fn route_for_link_from(value: &str, current: &str) -> Option<String> {
    let url = url::Url::parse(value).ok()?;
    if url.scheme() != "leetdesk" {
        return None;
    }
    let id = url.path().trim_start_matches('/');
    if !COURSES.iter().any(|c| c.id == id) {
        return None;
    }
    let answers = match url.host_str()? {
        "course" => false,
        "course-answer" => true,
        _ => return None,
    };
    let mut query = url.query_pairs();
    let language = match query.next().as_ref().map(|(k, v)| (k.as_ref(), v.as_ref())) {
        Some(("lang", "go")) => CodeLanguage::Go,
        Some(("lang", "java")) => CodeLanguage::Java,
        None => code_language(current),
        _ => return None,
    };
    if query.next().is_some() {
        return None;
    }
    Some(course_route(id, language, answers))
}

pub fn document(route: &str) -> Option<String> {
    let course = selected(route)?;
    let index = COURSES.iter().position(|c| c.id == course.id)?;
    let language = code_language(route);
    let answers = route.ends_with(":answers");
    let java = JAVA_EXPERIMENTS.get(&course.id);
    let (fence, code) = match (language, java) {
        (CodeLanguage::Java, Some(code)) => ("java", code.as_str()),
        _ => ("go", course.code.as_str()),
    };
    let mut body = format!(
        "# {}\n\n{} · 第 {} / {} 课\n\n## 先想一想\n\n{}\n\n",
        course.title,
        course.unit,
        index + 1,
        COURSES.len(),
        course.goal
    );
    body.push_str("## 先修知识\n\n");
    if course.prerequisites.is_empty() {
        body.push_str("这课可以直接读。\n\n");
    }
    for id in &course.prerequisites {
        if let Some(prerequisite) = COURSES.iter().find(|c| c.id == *id) {
            body.push_str(&format!(
                "- [{}]({})\n",
                prerequisite.title,
                course_link(id, language, false)
            ));
        }
    }
    body.push_str(&format!(
        "\n## 怎么想\n\n{}\n\n## 算一遍\n\n{}\n\n## {CODE_HEADING}\n\n",
        course.concept, course.trace
    ));
    if java.is_some() {
        let (name, other, target) = if fence == "java" {
            ("Java", "Go", CodeLanguage::Go)
        } else {
            ("Go", "Java", CodeLanguage::Java)
        };
        body.push_str(&format!(
            "**{name}** · [{other}]({})\n\n",
            course_link(&course.id, target, answers)
        ));
    } else {
        body.push_str("**Go** · Java 版尚未收录\n\n");
    }
    if fence == "java" && course.id == "slice" {
        body.push_str("正文用 Go 切片说明共享底层数据；Java 实验用数组和视图演示同一个区别，语法并不相同。\n\n");
    }
    let run_hint = if fence == "java" {
        "把代码保存为 `Main.java`，用 JDK 17 或更新版本运行 `java Main.java`。"
    } else {
        "先猜输出，再用 Go 跑一次。下面是独立的小程序。"
    };
    body.push_str(&format!(
        "{run_hint}\n\n```{fence}\n{}\n```\n\n预期输出：\n\n```text\n{}\n```\n\n## 复杂度与边界\n\n{}\n\n## 自己试一试\n\n{}\n\n",
        code.trim_end(), course.output, course.boundary, course.exercise,
    ));
    if answers {
        body.push_str(&format!(
            "## 核对思路\n\n{}\n\n[收起核对思路]({})\n\n",
            course.answer,
            course_link(&course.id, language, false)
        ));
    } else {
        body.push_str(&format!(
            "[展开答案]({})\n\n",
            course_link(&course.id, language, true)
        ));
    }
    body.push_str("## 继续学习\n\n");
    if index > 0 {
        let c = &COURSES[index - 1];
        body.push_str(&format!(
            "- 上一课：[{}]({})\n",
            c.title,
            course_link(&c.id, language, false)
        ));
    }
    if let Some(c) = COURSES.get(index + 1) {
        body.push_str(&format!(
            "- 下一课：[{}]({})\n",
            c.title,
            course_link(&c.id, language, false)
        ));
    }
    if !course.practice.is_empty() {
        body.push_str("\n想找题练，可以从这里开始：\n\n");
        for topic in &course.practice {
            body.push_str(&format!("- {topic}\n"));
        }
    }
    Some(body)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn code_and_answer_switch_independently() {
        let go = document("@course:start").unwrap();
        assert!(go.contains("```go\npackage main"));
        assert!(!go.contains("## 核对思路"));
        let java = document("@course:start:java:answers").unwrap();
        assert!(java.contains("```java"));
        assert!(java.contains("class Main"));
        assert!(!java.contains("```go"));
        assert!(java.contains("## 核对思路"));
        assert!(java.contains("leetdesk://course-answer/start?lang=go"));
        assert!(java.contains("leetdesk://course/complexity?lang=java"));
        let current = "@course:start:java";
        assert_eq!(
            route_for_link_from("leetdesk://course/array", current).as_deref(),
            Some("@course:array:java")
        );
        assert_eq!(
            route_for_link_from("leetdesk://course-answer/start?lang=go", current).as_deref(),
            Some("@course:start:answers")
        );
        assert!(route_for_link("leetdesk://course/start?lang=bogus").is_none());
    }

    #[test]
    fn every_course_has_a_runnable_java_document() {
        assert_eq!(
            JAVA_EXPERIMENTS.len(),
            COURSES.len(),
            "Java course coverage"
        );
        for course in COURSES.iter() {
            let java = &JAVA_EXPERIMENTS[&course.id];
            assert!(java.contains("static void main"), "{}", course.id);
            let rendered = document(&course_route(&course.id, CodeLanguage::Java, false)).unwrap();
            assert!(
                rendered.contains(&format!("```java\n{}", java.trim_end())),
                "{}",
                course.id
            );
            assert!(!rendered.contains("```go\n"), "{}", course.id);
            assert!(
                rendered.contains(&format!("```text\n{}", course.output)),
                "{}",
                course.id
            );
        }
    }

    #[test]
    fn courses_have_earlier_prerequisites_and_substantive_sections() {
        let mut seen = std::collections::HashSet::new();
        for course in COURSES.iter() {
            assert!(seen.insert(&course.id), "duplicate {}", course.id);
            for prerequisite in &course.prerequisites {
                assert!(
                    seen.contains(prerequisite),
                    "{} needs {} first",
                    course.id,
                    prerequisite
                );
                assert_ne!(prerequisite, &course.id);
            }
            for section in [
                &course.goal,
                &course.concept,
                &course.trace,
                &course.boundary,
                &course.exercise,
                &course.answer,
            ] {
                assert!(!section.trim().is_empty(), "empty section in {}", course.id);
            }
            assert!(course.code.starts_with("package main\n"));
            let doc = document(&format!("@course:{}", course.id)).unwrap();
            assert!(!doc.contains("## 核对思路"));
            assert!(
                document(&format!("@course:{}:answers", course.id))
                    .unwrap()
                    .contains("## 核对思路")
            );
            assert_eq!(
                route_for_link(&format!("leetdesk://course/{}", course.id)),
                Some(format!("@course:{}", course.id))
            );
        }
        assert!(route_for_link("https://example.com").is_none());
        assert!(route_for_link("leetdesk://course/missing").is_none());
    }
}
